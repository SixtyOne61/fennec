//! Unreal tools of a session: Live Coding, assets, the editor window,
//! project files, deep clean, remote execution. No state of their own: they
//! read the open project and ask the build part.

use super::{Outcome, Session};
use crate::errors;
use crate::events::{Pane, UiEvent};
use fennec_unreal::UnrealProject;
use fennec_unreal::live_coding::LiveCodingEvent;
use fennec_unreal::source_access;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Past this, a compile whose end never showed in the log (Live Coding not
/// started, log lost) no longer holds the Live Coding button.
const LIVE_CODING_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// The Live Coding compile under way.
#[derive(Default)]
pub(super) struct LiveCodingState {
    since: Option<Instant>,
    /// Asked by Fennec: its console is put away when it succeeds.
    requested: bool,
}

impl Session {
    fn ue_root(&self) -> Result<PathBuf, String> {
        self.unreal()
            .map(|p| p.info().root.clone())
            .ok_or_else(|| errors::NOT_UNREAL.into())
    }

    pub fn live_coding(&self) -> Outcome {
        let Ok(root) = self.ue_root() else {
            return Outcome::Blocked;
        };
        if self.editor_frozen() {
            return Outcome::Blocked;
        }
        // Before the request: the editor answers only once the console is
        // up, which takes a while the first time.
        self.live_coding_started(true);
        let result = self
            .core
            .remote()
            .ok_or_else(|| errors::DISCOVERY_UNAVAILABLE.to_string())
            .and_then(|r| r.live_coding_compile(&root).map_err(|e| e.to_string()));
        match result {
            Ok(()) => {
                self.bus.info(Pane::Editor, "Live Coding compile requested");
                Outcome::LiveCoding
            }
            Err(e) => {
                *self.build.live_coding.lock().expect("live coding") = LiveCodingState::default();
                self.bus.send(UiEvent::LiveCoding { compiling: false });
                self.bus
                    .notice("notice.editorUnreachable", Some(e), Some("focusEditor"));
                Outcome::Blocked
            }
        }
    }

    pub fn open_asset(&self, asset: &str) -> Result<(), String> {
        let root = self.ue_root()?;
        if self.editor_frozen() {
            return Ok(());
        }
        let remote = self.core.remote().ok_or(errors::DISCOVERY_UNAVAILABLE)?;
        remote.open_asset(&root, asset).map_err(|e| e.to_string())
    }

    fn live_coding_started(&self, requested: bool) {
        let mut lc = self.build.live_coding.lock().expect("live coding");
        lc.requested |= requested;
        if lc.since.replace(Instant::now()).is_none() {
            self.bus.send(UiEvent::LiveCoding { compiling: true });
        }
    }

    /// A Live Coding step read in the editor log, whoever asked for the
    /// compile (Fennec, or the editor's own shortcut).
    pub(super) fn on_live_coding_step(self: &Arc<Self>, step: LiveCodingEvent) {
        if !step.is_end() {
            self.live_coding_started(false);
            return;
        }
        let ended = std::mem::take(&mut *self.build.live_coding.lock().expect("live coding"));
        if ended.since.is_none() {
            return;
        }
        self.bus.send(UiEvent::LiveCoding { compiling: false });
        // A failure keeps the console up: its errors are there.
        let succeeded = matches!(
            step,
            LiveCodingEvent::Succeeded | LiveCodingEvent::NoChanges
        );
        if ended.requested && succeeded {
            // Off the log tail: finding the editor may ask it over the network.
            let me = Arc::downgrade(self);
            std::thread::spawn(move || {
                if let Some(me) = me.upgrade() {
                    fennec_unreal::minimize_live_coding_console(me.editor_pid());
                }
            });
        }
    }

    /// Frees the Live Coding button when the editor is gone or the compile's
    /// end never came. Called by the editor monitor.
    pub(super) fn check_live_coding(&self, editor_running: bool) {
        let mut lc = self.build.live_coding.lock().expect("live coding");
        let stale = lc
            .since
            .is_some_and(|t| !editor_running || t.elapsed() > LIVE_CODING_TIMEOUT);
        if stale {
            *lc = LiveCodingState::default();
            self.bus.send(UiEvent::LiveCoding { compiling: false });
        }
    }

    fn editor_pid(&self) -> Option<u32> {
        self.own_run_pid().or_else(|| self.debug_pid()).or_else(|| {
            // Frozen in the debugger, it would not answer before the timeout.
            if self.debug_paused() {
                return None;
            }
            let root = self.ue_root().ok()?;
            self.core.remote()?.editor_pid(&root).ok()
        })
    }

    /// The editor is paused in the debugger: remote execution would wait
    /// for its timeout. Says so (a notice, not an error) and true.
    fn editor_frozen(&self) -> bool {
        let paused = self.debug_paused();
        if paused {
            self.bus.notice("notice.editorPausedInDebugger", None, None);
        }
        paused
    }

    /// Brings the editor window to the front.
    pub fn focus_editor(&self) -> bool {
        self.editor_pid()
            .is_some_and(fennec_unreal::focus_process_window)
    }

    pub fn regenerate_project_files(self: &Arc<Self>) -> Result<(), String> {
        let project = self.unreal().ok_or(errors::NOT_UNREAL)?;
        let ue_project = project
            .as_any()
            .downcast_ref::<UnrealProject>()
            .ok_or(errors::NOT_UNREAL)?;
        self.spawn_build(ue_project.regenerate_project_files(), "projectfiles")
    }

    pub fn clean_plan(&self) -> Result<Vec<fennec_unreal::clean::CleanTarget>, String> {
        Ok(fennec_unreal::clean::plan(&self.ue_root()?))
    }

    pub fn deep_clean(&self, names: &[String]) -> Result<u64, String> {
        if self.editor_running() || self.build_running() {
            return Err(errors::CLEAN_BUSY.into());
        }
        fennec_unreal::clean::execute(&self.ue_root()?, names).map_err(|e| e.to_string())
    }

    pub fn enable_remote_in_project(&self) -> Result<(), String> {
        let project = self.unreal().ok_or(errors::NOT_UNREAL)?;
        fennec_unreal::config::enable_remote_execution(&project.info().file)
            .map_err(|e| e.to_string())
    }

    // ------------------------------------------------ Fennec in the editor

    fn engine(&self) -> Result<fennec_unreal::engine::EngineInstall, String> {
        let project = self.unreal().ok_or(errors::NOT_UNREAL)?;
        project
            .as_any()
            .downcast_ref::<UnrealProject>()
            .map(|p| p.engine.clone())
            .ok_or_else(|| errors::NOT_UNREAL.into())
    }

    pub fn source_access(&self) -> Result<source_access::Status, String> {
        Ok(source_access::status(&self.engine()?))
    }

    /// Builds the plugin for the project's engine; `finish_source_access`
    /// installs it once built.
    pub fn install_source_access(self: &Arc<Self>) -> Result<(), String> {
        let engine = self.engine()?;
        if fennec_unreal::editor_process::any_editor_running() {
            return Err(errors::CLOSE_EDITORS.into());
        }
        if self.build_running() {
            return Err(errors::BUILD_RUNNING.into());
        }
        let spec =
            source_access::prepare(&engine).map_err(|e| errors::with(errors::PLUGIN_INSTALL, e))?;
        self.build_source_access(spec)
    }

    pub(super) fn finish_source_access(&self) -> Result<(), String> {
        // Opened during the build: it holds the plugin and rewrites its settings.
        if fennec_unreal::editor_process::any_editor_running() {
            return Err(errors::CLOSE_EDITORS.into());
        }
        source_access::install(&self.engine()?).map_err(|e| errors::with(errors::PLUGIN_INSTALL, e))
    }

    pub fn remove_source_access(&self) -> Result<(), String> {
        let engine = self.engine()?;
        if fennec_unreal::editor_process::any_editor_running() {
            return Err(errors::CLOSE_EDITORS.into());
        }
        source_access::remove(&engine).map_err(|e| errors::with(errors::PLUGIN_INSTALL, e))
    }
}

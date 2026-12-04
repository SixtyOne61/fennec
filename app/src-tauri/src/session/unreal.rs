//! Unreal tools of a session: Live Coding, assets, the editor window,
//! project files, deep clean, remote execution. No state of their own: they
//! read the open project and ask the build part.

use super::{Outcome, Session};
use crate::events::Pane;
use fennec_unreal::UnrealProject;
use std::path::PathBuf;
use std::sync::Arc;

impl Session {
    fn ue_root(&self) -> Result<PathBuf, String> {
        self.unreal()
            .map(|p| p.info().root.clone())
            .ok_or_else(|| "not an Unreal project".into())
    }

    pub fn live_coding(&self) -> Outcome {
        let Ok(root) = self.ue_root() else {
            return Outcome::Blocked;
        };
        let result = self
            .core
            .remote()
            .ok_or_else(|| "discovery unavailable".to_string())
            .and_then(|r| r.live_coding_compile(&root).map_err(|e| e.to_string()));
        match result {
            Ok(()) => {
                self.bus.info(Pane::Editor, "Live Coding compile requested");
                Outcome::LiveCoding
            }
            Err(e) => {
                self.bus
                    .notice("notice.editorUnreachable", Some(e), Some("focusEditor"));
                Outcome::Blocked
            }
        }
    }

    pub fn open_asset(&self, asset: &str) -> Result<(), String> {
        let root = self.ue_root()?;
        let remote = self.core.remote().ok_or("discovery unavailable")?;
        remote.open_asset(&root, asset).map_err(|e| e.to_string())
    }

    /// Brings the editor window to the front.
    pub fn focus_editor(&self) -> bool {
        let pid = self.own_run_pid().or_else(|| {
            let root = self.ue_root().ok()?;
            self.core.remote()?.editor_pid(&root).ok()
        });
        pid.is_some_and(fennec_unreal::focus_process_window)
    }

    pub fn regenerate_project_files(self: &Arc<Self>) -> Result<(), String> {
        let project = self.unreal().ok_or("not an Unreal project")?;
        let ue_project = project
            .as_any()
            .downcast_ref::<UnrealProject>()
            .ok_or("not an Unreal project")?;
        self.spawn_build(ue_project.regenerate_project_files(), "projectfiles")
    }

    pub fn clean_plan(&self) -> Result<Vec<fennec_unreal::clean::CleanTarget>, String> {
        Ok(fennec_unreal::clean::plan(&self.ue_root()?))
    }

    pub fn deep_clean(&self, names: &[String]) -> Result<u64, String> {
        if self.editor_running() || self.build_running() {
            return Err("close the editor and wait for the build to finish first".into());
        }
        fennec_unreal::clean::execute(&self.ue_root()?, names).map_err(|e| e.to_string())
    }

    pub fn enable_remote_in_project(&self) -> Result<(), String> {
        let project = self.unreal().ok_or("not an Unreal project")?;
        fennec_unreal::config::enable_remote_execution(&project.info().file)
            .map_err(|e| e.to_string())
    }
}

//! One window = one project. [`Session`] is a thin owner of the parts of a
//! window, each with its own lock and file:
//!
//! - [`build`]: build / run / editor: processes, log tails, the editor
//!   monitor, problems;
//! - [`navigation`]: files, the symbol index and the engine headers, the
//!   Ctrl+P / Ctrl+T pickers, recent files;
//! - [`ai`]: the semantic search pipeline and explanations (the hand-off
//!   reads the navigation part, see `crate::handoff`);
//! - [`unreal`]: Unreal tools (no state of their own);
//! - [`debug`]: the debug session and the breakpoints (module `debug`).
//!
//! The open project itself (project, selection, run mode, launch
//! arguments) is kept here, behind `opened`.
//!
//! # Locks
//!
//! The locks of the session are `opened`, the build part's state and its
//! problems, the navigation part's state, the AI part's state and the debug
//! part's state. Each is a
//! leaf: it is taken, read or written, and released before anything else is
//! called (another part, the core's `settings` / `registry`, the event bus,
//! the shared engine index table, a picker's own lock). No method holds two
//! of them at once, so there is no order to keep between them.
//!
//! The one nesting allowed is a part calling, under its own lock, an object
//! it owns (the AI part pauses its semantic pipeline); such objects never
//! call back into the session.
//!
//! A part never reads another part's state: it calls the other part's
//! methods. The effects that cross parts (a build pauses the index and the
//! semantic pipeline and unloads the models; closing the project stops
//! everything) go through [`Parts`] and the rules below it.

mod ai;
mod build;
mod debug;
mod navigation;
mod unreal;

pub use build::Outcome;
pub use debug::{
    DebugEngineKind, DebugFileBreakpoints, DebugLocation, DebugPhase, DebugProcess, DebugStack,
    DebugStatus, DebugStepKind, DebugTarget, DebugVariables,
};

use crate::core::AppCore;
use crate::events::EventBus;
use fennec_core::{Project, ProjectInfo, RunMode, Selection};
use fennec_settings::{Layout, ProjectState};
use fennec_unreal::{UnrealProject, settings as ue};
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The project open in the window.
#[derive(Default)]
struct Opened {
    project: Option<Arc<dyn Project>>,
    plain_root: Option<PathBuf>,
    selection: Option<Selection>,
    run_mode: Option<RunMode>,
    /// Extra arguments for Play / Run, as typed.
    launch_args: String,
}

pub struct Session {
    pub label: String,
    pub bus: EventBus,
    core: Arc<AppCore>,
    opened: Mutex<Opened>,
    build: build::BuildPart,
    navigation: navigation::NavigationPart,
    ai: ai::AiPart,
    debug: debug::DebugPart,
    /// Text search (see `search::start`).
    pub searches: crate::search::Searches,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct OpenedProject {
    pub info: ProjectInfo,
    pub selection: Selection,
    pub run_mode: Option<RunMode>,
    pub launch_args: String,
    pub muted_categories: Vec<String>,
    pub remote_enabled_in_project: bool,
    pub layout: Layout,
}

impl Session {
    pub fn new(label: String, core: Arc<AppCore>) -> Arc<Self> {
        Arc::new(Self {
            label,
            bus: EventBus::new(),
            core,
            opened: Mutex::default(),
            build: Default::default(),
            navigation: Default::default(),
            ai: Default::default(),
            debug: Default::default(),
            searches: Default::default(),
        })
    }

    pub fn core(&self) -> &Arc<AppCore> {
        &self.core
    }

    fn opened(&self) -> MutexGuard<'_, Opened> {
        self.opened.lock().expect("opened project")
    }

    pub fn project(&self) -> Option<Arc<dyn Project>> {
        self.opened().project.clone()
    }

    pub fn project_root(&self) -> Option<PathBuf> {
        let o = self.opened();
        o.project
            .as_ref()
            .map(|p| p.info().root.clone())
            .or_else(|| o.plain_root.clone())
    }

    fn unreal(&self) -> Option<Arc<dyn Project>> {
        self.project().filter(|p| p.as_any().is::<UnrealProject>())
    }

    fn selection(&self) -> Option<Selection> {
        self.opened().selection.clone()
    }

    fn run_mode(&self) -> Option<RunMode> {
        self.opened().run_mode
    }

    fn launch_args(&self) -> String {
        self.opened().launch_args.clone()
    }

    // ---------------------------------------------------------------- open

    pub fn open(self: &Arc<Self>, project: Box<dyn Project>) -> OpenedProject {
        self.shutdown();
        let project: Arc<dyn Project> = Arc::from(project);
        let info = project.info().clone();
        let saved = self.core.store.project_state(&info.root);
        let selection = saved
            .selection
            .clone()
            .filter(|s| {
                info.configurations.contains(&s.configuration)
                    && info.targets.iter().any(|t| t.name == s.target)
            })
            .unwrap_or_else(|| info.default_selection.clone());
        let run_mode = saved
            .run_mode
            .filter(|m| info.run_modes.contains(m))
            .or(info.run_modes.first().copied());
        *self.opened() = Opened {
            project: Some(project.clone()),
            plain_root: None,
            selection: Some(selection.clone()),
            run_mode,
            launch_args: saved.launch_args.clone(),
        };
        self.open_files(&info.root, saved.recent_files.clone());
        self.sync_index();
        self.reset_problems();

        let mut remote_enabled = false;
        if let Some(ue_project) = project.as_any().downcast_ref::<UnrealProject>() {
            remote_enabled = fennec_unreal::config::remote_execution_enabled(&info.file);
            let follow = self
                .core
                .module_value(fennec_unreal::MODULE_ID, ue::FOLLOW_EXTERNAL_SESSIONS)
                == Value::Bool(true);
            if follow {
                self.start_editor_tail(ue_project);
            }
            self.start_monitor(ue_project, info.root.clone());
        }
        self.debug_load();
        let mut layout = saved.layout;
        layout.drop_missing(&info.root);
        OpenedProject {
            info,
            selection,
            run_mode,
            launch_args: saved.launch_args,
            muted_categories: saved.muted_categories,
            remote_enabled_in_project: remote_enabled,
            layout,
        }
    }

    /// Plain folder mode: no build actions, but files, tree and layout.
    /// Returns the layout saved for the folder.
    pub fn open_plain(&self, root: PathBuf) -> Layout {
        self.shutdown();
        let saved = self.core.store.project_state(&root);
        let mut layout = saved.layout;
        layout.drop_missing(&root);
        {
            let mut o = self.opened();
            o.project = None;
            o.plain_root = Some(root.clone());
        }
        self.open_files(&root, saved.recent_files);
        self.sync_index();
        layout
    }

    /// Stops background work tied to the project. A running editor or game
    /// is left alone; builds are stopped.
    pub fn shutdown(&self) {
        close(self);
    }

    // ------------------------------------------------------- project state

    fn update_project_state(&self, f: impl FnOnce(&mut ProjectState)) {
        let Some(root) = self.project_root() else {
            return;
        };
        let mut state = self.core.store.project_state(&root);
        f(&mut state);
        let _ = self.core.store.save_project_state(&root, &state);
    }

    pub fn set_selection(&self, selection: Selection, run_mode: Option<RunMode>) {
        {
            let mut o = self.opened();
            o.selection = Some(selection.clone());
            o.run_mode = run_mode;
        }
        self.update_project_state(|st| {
            st.selection = Some(selection);
            st.run_mode = run_mode;
        });
    }

    pub fn set_launch_args(&self, args: String) {
        self.opened().launch_args = args.clone();
        self.update_project_state(|st| st.launch_args = args);
    }

    pub fn set_layout(&self, layout: Layout) {
        self.update_project_state(|st| st.layout = layout);
    }

    pub fn set_muted_categories(&self, categories: Vec<String>) {
        self.update_project_state(|st| st.muted_categories = categories);
    }
}

// ------------------------------------------------------------ cross-part

/// What one part asks of the others. [`Session`] implements it; the rules
/// below only use it, so they are tested with a fake.
trait Parts {
    /// Pauses (or resumes) parsing in the symbol index.
    fn pause_index(&self, paused: bool);
    /// A build or a Play / Run started or ended (`None`: unchanged). The
    /// semantic pipeline waits while either runs.
    fn set_ai_busy(&self, building: Option<bool>, playing: Option<bool>);
    /// Stops the idle AI servers so the editor gets the GPU.
    fn unload_models(&self);
    fn cancel_search(&self);
    /// Deletes the context files handed to an external agent.
    fn remove_handoff_files(&self);
    /// Stops the debug session (a launched debuggee killed, an attached one
    /// detached) and forgets the breakpoints.
    fn close_debug(&self);
    /// Stops the log tails, the monitor and the build; forgets the run.
    fn close_build(&self);
    /// Drops the semantic pipeline.
    fn close_ai(&self);
    /// Drops the index and the pickers and closes the files.
    fn close_navigation(&self);
}

/// A build starts (`running`) or ends: it must not compete with parsing,
/// embedding or the models for the CPU and the GPU.
fn build_changed(parts: &impl Parts, running: bool) {
    if running {
        parts.unload_models();
    }
    parts.pause_index(running);
    parts.set_ai_busy(Some(running), None);
}

/// A Play / Run starts or ends: the editor needs the GPU.
fn run_changed(parts: &impl Parts, running: bool) {
    if running {
        parts.unload_models();
    }
    parts.set_ai_busy(None, Some(running));
}

/// The project closes (or another one opens in the window).
fn close(parts: &impl Parts) {
    parts.cancel_search();
    // While the project is still known: the files are named after it.
    parts.remove_handoff_files();
    parts.close_debug();
    parts.close_build();
    // Before the files: the vectors and the index follow their watcher.
    parts.close_ai();
    parts.close_navigation();
}

impl Parts for Session {
    fn pause_index(&self, paused: bool) {
        self.set_index_paused(paused);
    }

    fn set_ai_busy(&self, building: Option<bool>, playing: Option<bool>) {
        self.ai.set_busy(building, playing);
    }

    fn unload_models(&self) {
        self.core.unload_ai_for_gpu();
    }

    fn cancel_search(&self) {
        self.searches.cancel();
    }

    fn remove_handoff_files(&self) {
        if let Some(root) = self.project_root() {
            crate::handoff::remove_project_files(&crate::handoff::context_dir(), &root);
        }
    }

    fn close_debug(&self) {
        self.debug_close();
    }

    fn close_build(&self) {
        self.build_close();
    }

    fn close_ai(&self) {
        self.ai_close();
    }

    fn close_navigation(&self) {
        self.navigation_close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the calls, in order.
    #[derive(Default)]
    struct Fake(RefCell<Vec<String>>);

    impl Fake {
        fn log(&self, s: impl Into<String>) {
            self.0.borrow_mut().push(s.into());
        }
        fn calls(&self) -> Vec<String> {
            self.0.borrow().clone()
        }
    }

    impl Parts for Fake {
        fn pause_index(&self, paused: bool) {
            self.log(format!("pause_index {paused}"));
        }
        fn set_ai_busy(&self, building: Option<bool>, playing: Option<bool>) {
            self.log(format!("ai_busy {building:?} {playing:?}"));
        }
        fn unload_models(&self) {
            self.log("unload_models");
        }
        fn cancel_search(&self) {
            self.log("cancel_search");
        }
        fn remove_handoff_files(&self) {
            self.log("remove_handoff_files");
        }
        fn close_debug(&self) {
            self.log("close_debug");
        }
        fn close_build(&self) {
            self.log("close_build");
        }
        fn close_ai(&self) {
            self.log("close_ai");
        }
        fn close_navigation(&self) {
            self.log("close_navigation");
        }
    }

    #[test]
    fn a_build_start_pauses_the_index_and_the_pipeline_and_unloads_the_models() {
        let f = Fake::default();
        build_changed(&f, true);
        assert_eq!(
            f.calls(),
            [
                "unload_models",
                "pause_index true",
                "ai_busy Some(true) None"
            ]
        );
    }

    #[test]
    fn a_build_end_resumes_without_touching_the_models() {
        let f = Fake::default();
        build_changed(&f, false);
        assert_eq!(f.calls(), ["pause_index false", "ai_busy Some(false) None"]);
    }

    #[test]
    fn a_run_pauses_the_pipeline_and_unloads_the_models_but_not_the_index() {
        let f = Fake::default();
        run_changed(&f, true);
        run_changed(&f, false);
        assert_eq!(
            f.calls(),
            [
                "unload_models",
                "ai_busy None Some(true)",
                "ai_busy None Some(false)"
            ]
        );
    }

    #[test]
    fn closing_the_project_stops_everything_ai_before_files() {
        let f = Fake::default();
        close(&f);
        assert_eq!(
            f.calls(),
            [
                "cancel_search",
                "remove_handoff_files",
                "close_debug",
                "close_build",
                "close_ai",
                "close_navigation"
            ]
        );
    }
}

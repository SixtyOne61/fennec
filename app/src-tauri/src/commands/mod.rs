//! IPC commands called by the frontend, by domain (the same as the parts
//! of `crate::session`). Command names and payloads are those the
//! frontend's `ipc.ts` uses.

mod ai;
mod app;
mod build;
mod debug;
mod navigation;
mod unreal;

pub use ai::*;
pub use app::*;
pub use build::*;
pub use debug::*;
pub use navigation::*;
pub use unreal::*;

use crate::core::AppCore;
use crate::session::Session;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State, WebviewWindow};

#[derive(Default)]
pub struct Sessions(pub Mutex<HashMap<String, Arc<Session>>>);

impl Sessions {
    pub fn get(&self, label: &str, core: &Arc<AppCore>) -> Arc<Session> {
        self.0
            .lock()
            .expect("sessions")
            .entry(label.to_string())
            .or_insert_with(|| Session::new(label.to_string(), core.clone()))
            .clone()
    }

    pub fn remove(&self, label: &str) {
        let removed = self.0.lock().expect("sessions").remove(label);
        if let Some(s) = removed {
            s.shutdown();
            // The AI servers serve every window: stopped with the last project.
            if self.all().iter().all(|s| s.project_root().is_none()) {
                s.core().stop_ai_servers();
            }
        }
    }

    /// Closes the window's project: its session ends and an empty one takes
    /// its place on the same event channel. The window subscribes once, at
    /// startup: without it the next project's events would reach no one.
    pub fn replace(&self, label: &str, core: &Arc<AppCore>) {
        let channel = self
            .0
            .lock()
            .expect("sessions")
            .get(label)
            .and_then(|s| s.bus.channel());
        self.remove(label);
        if let Some(channel) = channel {
            self.get(label, core).bus.subscribe(channel);
        }
    }

    pub fn all(&self) -> Vec<Arc<Session>> {
        self.0.lock().expect("sessions").values().cloned().collect()
    }

    /// Window whose project root holds `file`, if any.
    pub fn window_for_file(&self, file: &Path) -> Option<String> {
        let roots: Vec<(String, PathBuf)> = self
            .0
            .lock()
            .expect("sessions")
            .values()
            .filter_map(|s| s.project_root().map(|r| (s.label.clone(), r)))
            .collect();
        crate::cli::window_for_file(&roots, file)
    }

    /// Window already showing the project at `root`, if any.
    pub fn window_for_root(&self, root: &Path) -> Option<String> {
        let norm = |p: &Path| {
            p.to_string_lossy()
                .replace('\\', "/")
                .trim_end_matches('/')
                .to_lowercase()
        };
        self.0
            .lock()
            .expect("sessions")
            .values()
            .find(|s| s.project_root().is_some_and(|r| norm(&r) == norm(root)))
            .map(|s| s.label.clone())
    }
}

pub(crate) type Core<'a> = State<'a, Arc<AppCore>>;

pub(crate) fn session(
    window: &WebviewWindow,
    core: &Core,
    sessions: &State<Sessions>,
) -> Arc<Session> {
    sessions.get(window.label(), core)
}

/// Window label of the main window helper, used by `lib.rs`.
pub fn focus(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

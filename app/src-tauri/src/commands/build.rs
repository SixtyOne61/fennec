//! Build / run / editor commands.

use super::{Core, Sessions, session};
use crate::session::Outcome;
use fennec_core::{Action, RunMode, Selection};
use fennec_diagnostics::{Problem, ProblemSource};
use tauri::{State, WebviewWindow};

#[tauri::command]
pub fn set_selection(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    selection: Selection,
    run_mode: Option<RunMode>,
) {
    session(&window, &core, &sessions).set_selection(selection, run_mode);
}

/// Off the main thread, like `play`: with the editor open it may ask it for
/// a Live Coding compile, which can take seconds to answer.
#[tauri::command]
pub async fn build(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    action: Action,
    strategy: Option<String>,
) -> Result<Outcome, String> {
    let s = session(&window, &core, &sessions);
    tauri::async_runtime::spawn_blocking(move || s.build(action, strategy.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

/// Off the main thread: with the editor open it asks it for a Live Coding
/// compile and for its window, over the network.
#[tauri::command]
pub async fn play(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    build_first: bool,
) -> Result<Outcome, String> {
    let s = session(&window, &core, &sessions);
    tauri::async_runtime::spawn_blocking(move || s.play(build_first))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn stop(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    session(&window, &core, &sessions).stop();
}

#[tauri::command]
pub fn problems(window: WebviewWindow, core: Core, sessions: State<Sessions>) -> Vec<Problem> {
    session(&window, &core, &sessions).problems()
}

#[tauri::command]
pub fn clear_problems(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    source: ProblemSource,
) {
    session(&window, &core, &sessions).clear_problems_cmd(source);
}

#[tauri::command]
pub fn set_launch_args(window: WebviewWindow, core: Core, sessions: State<Sessions>, args: String) {
    session(&window, &core, &sessions).set_launch_args(args);
}

#[tauri::command]
pub fn set_muted_categories(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    categories: Vec<String>,
) {
    session(&window, &core, &sessions).set_muted_categories(categories);
}

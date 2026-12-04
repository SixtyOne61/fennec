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

#[tauri::command]
pub fn build(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    action: Action,
    strategy: Option<String>,
) -> Result<Outcome, String> {
    session(&window, &core, &sessions).build(action, strategy.as_deref())
}

#[tauri::command]
pub fn play(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    build_first: bool,
) -> Result<Outcome, String> {
    session(&window, &core, &sessions).play(build_first)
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

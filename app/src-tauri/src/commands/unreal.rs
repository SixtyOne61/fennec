//! Unreal tools commands.

use super::{Core, Sessions, session};
use crate::session::Outcome;
use tauri::{State, WebviewWindow};

#[tauri::command]
pub fn unreal_open_asset(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    asset: String,
) -> Result<(), String> {
    session(&window, &core, &sessions).open_asset(&asset)
}

#[tauri::command]
pub fn unreal_live_coding(window: WebviewWindow, core: Core, sessions: State<Sessions>) -> Outcome {
    session(&window, &core, &sessions).live_coding()
}

#[tauri::command]
pub fn unreal_focus_editor(window: WebviewWindow, core: Core, sessions: State<Sessions>) -> bool {
    session(&window, &core, &sessions).focus_editor()
}

#[tauri::command]
pub fn unreal_regenerate(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
) -> Result<(), String> {
    session(&window, &core, &sessions).regenerate_project_files()
}

#[tauri::command]
pub fn unreal_clean_plan(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
) -> Result<Vec<fennec_unreal::clean::CleanTarget>, String> {
    session(&window, &core, &sessions).clean_plan()
}

#[tauri::command]
pub fn unreal_clean(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    names: Vec<String>,
) -> Result<u64, String> {
    session(&window, &core, &sessions).deep_clean(&names)
}

#[tauri::command]
pub fn unreal_enable_remote(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
) -> Result<(), String> {
    session(&window, &core, &sessions).enable_remote_in_project()
}

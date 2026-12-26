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

/// Off the main thread: the editor may take seconds to answer (it starts the
/// Live Coding console first), the window would freeze meanwhile.
#[tauri::command]
pub async fn unreal_live_coding(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
) -> Result<Outcome, String> {
    let s = session(&window, &core, &sessions);
    tauri::async_runtime::spawn_blocking(move || s.live_coding())
        .await
        .map_err(|e| e.to_string())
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

/// Whether the Unreal editor opens code in Fennec, for this project's engine.
#[tauri::command]
pub fn unreal_source_access(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
) -> Result<fennec_unreal::source_access::Status, String> {
    session(&window, &core, &sessions).source_access()
}

#[tauri::command]
pub fn unreal_install_source_access(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
) -> Result<(), String> {
    session(&window, &core, &sessions).install_source_access()
}

#[tauri::command]
pub fn unreal_remove_source_access(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
) -> Result<(), String> {
    session(&window, &core, &sessions).remove_source_access()
}

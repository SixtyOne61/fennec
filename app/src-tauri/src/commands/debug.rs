//! Debug commands (module `debug`, ADR-0012).

use super::{Core, Sessions, session};
use crate::session::{
    DebugProcess, DebugStack, DebugStatus, DebugStepKind, DebugTarget, DebugVariables, Outcome,
};
use tauri::{State, WebviewWindow};

/// The session phase and the breakpoints, for the module's frontend when it
/// loads.
#[tauri::command]
pub fn debug_status(window: WebviewWindow, core: Core, sessions: State<Sessions>) -> DebugStatus {
    session(&window, &core, &sessions).debug_status()
}

/// Starts a debug session; it goes on as `debug*` events.
#[tauri::command]
pub fn debug_start(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    target: DebugTarget,
) -> Result<(), String> {
    session(&window, &core, &sessions).debug_start(target)
}

/// "Attach to process…": the processes of the user, the project's and the
/// editors first. Off the main thread: it reads every process's modules.
#[tauri::command]
pub async fn debug_processes(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
) -> Result<Vec<DebugProcess>, String> {
    let s = session(&window, &core, &sessions);
    tauri::async_runtime::spawn_blocking(move || s.debug_processes())
        .await
        .map_err(|e| e.to_string())?
}

/// Attaches to a process; Stop then detaches (the process is never
/// killed).
#[tauri::command]
pub fn debug_attach(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    pid: u32,
) -> Result<(), String> {
    session(&window, &core, &sessions).debug_attach(pid)
}

/// Debug (Alt+F5): builds like Play, then starts the editor under the debug
/// host.
#[tauri::command]
pub fn debug_play(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
) -> Result<Outcome, String> {
    session(&window, &core, &sessions).debug_play()
}

/// "Don't show again for this engine" on the "no engine symbols" notice.
#[tauri::command]
pub fn debug_symbols_notice_off(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    engine: String,
) -> Result<(), String> {
    session(&window, &core, &sessions).debug_symbols_notice_off(&engine)
}

/// Stop (launched) or Detach (attached).
#[tauri::command]
pub fn debug_stop(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    session(&window, &core, &sessions).debug_stop();
}

/// Replaces the breakpoints of a file (absolute path, a C++ file of the
/// project or the engine); no line removes them. Saved per project.
#[tauri::command]
pub fn debug_set_breakpoints(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    path: String,
    lines: Vec<u32>,
) -> Result<(), String> {
    session(&window, &core, &sessions).debug_set_breakpoints(path, lines)
}

/// Palette "Remove all breakpoints".
#[tauri::command]
pub fn debug_clear_breakpoints(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    session(&window, &core, &sessions).debug_clear_breakpoints();
}

/// Continue (F5 while paused).
#[tauri::command]
pub fn debug_continue(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    session(&window, &core, &sessions).debug_continue();
}

/// Pause (Ctrl+Alt+Pause) while the debuggee runs.
#[tauri::command]
pub fn debug_pause(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    session(&window, &core, &sessions).debug_pause();
}

/// Step over (F10), into (F11) or out (Shift+F11) while paused.
#[tauri::command]
pub fn debug_step(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    kind: DebugStepKind,
) {
    session(&window, &core, &sessions).debug_step_once(kind);
}

/// "Load more" of the call stack: frames from `start` of the stop `stop`.
/// Off the main thread: it waits for the debug host.
#[tauri::command]
pub async fn debug_stack(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    stop: u64,
    start: u32,
) -> Result<DebugStack, String> {
    let s = session(&window, &core, &sessions);
    tauri::async_runtime::spawn_blocking(move || s.debug_stack(stop, start))
        .await
        .map_err(|e| e.to_string())?
}

/// The first page of the locals of a frame (`frame`: its id in the stack)
/// of the stop `stop`, through natvis. Off the main thread: it waits for
/// the debug host.
#[tauri::command]
pub async fn debug_locals(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    stop: u64,
    frame: i64,
) -> Result<DebugVariables, String> {
    let s = session(&window, &core, &sessions);
    tauri::async_runtime::spawn_blocking(move || s.debug_locals(stop, frame))
        .await
        .map_err(|e| e.to_string())?
}

/// A page of the children of a value (`reference`) from `start`: on
/// expanding it, or "Load more". Off the main thread: it waits for the
/// debug host.
#[tauri::command]
pub async fn debug_variables(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    stop: u64,
    reference: i64,
    start: u32,
) -> Result<DebugVariables, String> {
    let s = session(&window, &core, &sessions);
    tauri::async_runtime::spawn_blocking(move || s.debug_variables(stop, reference, start))
        .await
        .map_err(|e| e.to_string())?
}

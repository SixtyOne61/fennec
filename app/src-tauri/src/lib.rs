//! Fennec desktop app: a thin Tauri shell over the `fennec-*` crates.

#[cfg(test)]
mod bindings;
mod cli;
mod commands;
mod context_menu;
mod core;
pub mod debug_host;
mod errors;
mod events;
mod handoff;
mod logging;
pub mod mcp;
mod search;
mod session;

use crate::core::AppCore;
use commands::Sessions;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

static WINDOW_COUNTER: AtomicUsize = AtomicUsize::new(1);

/// Opens a new window, optionally with a path to open.
pub fn open_window(app: &AppHandle, path: Option<PathBuf>) -> tauri::Result<()> {
    open_window_at(app, path, Vec::new())
}

/// Same, plus files to show once the project is open.
fn open_window_at(
    app: &AppHandle,
    path: Option<PathBuf>,
    gotos: Vec<cli::Goto>,
) -> tauri::Result<()> {
    let label = format!("w{}", WINDOW_COUNTER.fetch_add(1, Ordering::Relaxed));
    let core = app.state::<Arc<AppCore>>();
    if let Some(p) = path {
        set_pending(&core, &label, p, gotos);
    }
    WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title("Fennec")
        .inner_size(1280.0, 800.0)
        .min_inner_size(720.0, 480.0)
        .build()?;
    Ok(())
}

/// What the window `label` opens and shows when it loads.
fn set_pending(core: &AppCore, label: &str, open: PathBuf, gotos: Vec<cli::Goto>) {
    core.opening
        .lock()
        .expect("opening")
        .insert(label.into(), cli::root_of(&open));
    core.pending_open
        .lock()
        .expect("pending")
        .insert(label.into(), open);
    core.pending_goto
        .lock()
        .expect("pending")
        .insert(label.into(), gotos);
}

/// A second launch (`fennec <path>`, `fennec <file>:<line>`, the Explorer
/// menu, the Unreal plugin) lands here.
fn on_second_instance(app: &AppHandle, args: Vec<String>, cwd: String) {
    let core = app.state::<Arc<AppCore>>();
    let Some(plan) = cli::parse_system_args(&args, Path::new(&cwd))
        .and_then(|r| cli::plan(r, &core.providers()))
    else {
        let _ = open_window(app, None);
        return;
    };
    // The windows still opening their project count too.
    let mut roots = app.state::<Sessions>().roots();
    roots.extend(core.opening.lock().expect("opening").clone());
    let window = match plan.gotos.first() {
        Some(g) if !plan.explicit => cli::window_for_file(&roots, &g.path),
        _ => cli::window_for_root(&roots, &cli::root_of(&plan.open)),
    };
    let Some(label) = window else {
        let _ = open_window_at(app, Some(plan.open), plan.gotos);
        return;
    };
    commands::focus(app, &label);
    if plan.gotos.is_empty() {
        return;
    }
    core.pending_goto
        .lock()
        .expect("pending")
        .entry(label.clone())
        .or_default()
        .extend(plan.gotos);
    // To that window only: `emit` would reach every window. Nobody listens
    // while it loads: it takes the files once its project is open.
    let _ = app.emit_to(
        tauri::EventTarget::webview_window(label.as_str()),
        "open-at",
        (),
    );
}

/// First launch: what the command line asks for.
fn launch_target(core: &AppCore) {
    let request = cli::parse_system_args(
        &std::env::args().collect::<Vec<_>>(),
        &std::env::current_dir().unwrap_or_default(),
    );
    if let Some(plan) = request.and_then(|r| cli::plan(r, &core.providers())) {
        set_pending(core, "main", plan.open, plan.gotos);
    }
}

pub fn run() {
    logging::init();
    let started = std::time::Instant::now();
    let store = fennec_settings::Store::system().expect("no config directory for this user");
    let first_run = !store.settings_path().exists();
    let core = Arc::new(AppCore::new(store));
    if first_run {
        // The Explorer entry is added by the installer (its own prompt) and
        // toggled in Settings; nothing to do here but write the defaults.
        core.persist_modules();
    }

    launch_target(&core);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            on_second_instance(app, args, cwd)
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            crate::core::set_app_handle(app.handle().clone());
            crate::mcp::sync(app.handle());
            // Context files of hand-offs older than a day (left by a crash, or
            // by a project still open when Fennec was killed).
            handoff::remove_old_files(
                &handoff::context_dir(),
                handoff::MAX_AGE,
                std::time::SystemTime::now(),
            );
            Ok(())
        })
        .manage(core)
        .manage(Sessions::default())
        .on_page_load(move |webview, payload| {
            // `scripts/measure-perf.ps1` sets FENNEC_STARTUP_FILE to measure
            // the time until the first page is loaded (not just the window).
            if webview.label() == "main"
                && matches!(payload.event(), tauri::webview::PageLoadEvent::Finished)
                && let Some(path) = std::env::var_os("FENNEC_STARTUP_FILE")
            {
                let _ = std::fs::write(path, started.elapsed().as_millis().to_string());
            }
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                let core = window.app_handle().state::<Arc<AppCore>>();
                core.opening.lock().expect("opening").remove(window.label());
                core.pending_goto
                    .lock()
                    .expect("pending")
                    .remove(window.label());
                window
                    .app_handle()
                    .state::<Sessions>()
                    .remove(window.label());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::subscribe,
            commands::take_gotos,
            commands::resolve_path,
            commands::open_project,
            commands::open_plain_folder,
            commands::open_in_new_window,
            commands::close_project,
            commands::set_selection,
            commands::build,
            commands::play,
            commands::stop,
            commands::problems,
            commands::clear_problems,
            commands::set_muted_categories,
            commands::set_layout,
            commands::set_launch_args,
            commands::read_text_file,
            commands::files_list_folder,
            commands::fuzzy_open,
            commands::fuzzy_query,
            commands::fuzzy_close,
            commands::record_recent_file,
            commands::files_search,
            commands::files_search_cancel,
            commands::reveal_in_explorer,
            commands::open_logs_folder,
            commands::open_external,
            commands::set_module_enabled,
            commands::set_module_setting,
            commands::index_status,
            commands::index_rebuild,
            commands::semantic_status,
            commands::semantic_search,
            commands::semantic_prepare,
            commands::semantic_rebuild,
            commands::semantic_cancel,
            commands::explain,
            commands::explain_cancel,
            handoff::agent_context,
            handoff::agent_handoff,
            commands::index_definitions,
            commands::index_local_declaration,
            commands::index_resolve_include,
            commands::index_counterparts,
            commands::index_who_includes,
            commands::index_symbols_open,
            commands::index_symbols_query,
            commands::index_symbols_close,
            commands::index_outline,
            commands::ai_install_status,
            commands::ai_download,
            commands::ai_cancel_download,
            commands::ai_runtime_status,
            commands::ai_stop_servers,
            commands::save_settings,
            commands::export_settings,
            commands::import_settings_commands,
            commands::import_settings,
            commands::forget_recent,
            commands::set_context_menu,
            commands::unreal_open_asset,
            commands::unreal_live_coding,
            commands::unreal_focus_editor,
            commands::unreal_regenerate,
            commands::unreal_clean_plan,
            commands::unreal_clean,
            commands::unreal_enable_remote,
            commands::unreal_source_access,
            commands::unreal_install_source_access,
            commands::unreal_remove_source_access,
            commands::debug_status,
            commands::debug_start,
            commands::debug_play,
            commands::debug_processes,
            commands::debug_attach,
            commands::debug_symbols_notice_off,
            commands::debug_stop,
            commands::debug_set_breakpoints,
            commands::debug_clear_breakpoints,
            commands::debug_continue,
            commands::debug_pause,
            commands::debug_step,
            commands::debug_stack,
            commands::debug_locals,
            commands::debug_variables,
            mcp::mcp_info,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Fennec");
}

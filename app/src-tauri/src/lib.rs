//! Fennec desktop app: a thin Tauri shell over the `fennec-*` crates.

mod commands;
mod context_menu;
mod core;
mod events;
pub mod mcp;
mod search;
mod session;

use crate::core::AppCore;
use commands::Sessions;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

static WINDOW_COUNTER: AtomicUsize = AtomicUsize::new(1);

/// Opens a new window, optionally with a path to open.
pub fn open_window(app: &AppHandle, path: Option<PathBuf>) -> tauri::Result<()> {
    let label = format!("w{}", WINDOW_COUNTER.fetch_add(1, Ordering::Relaxed));
    if let Some(p) = path {
        app.state::<Arc<AppCore>>()
            .pending_open
            .lock()
            .expect("pending")
            .insert(label.clone(), p);
    }
    WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title("Fennec")
        .inner_size(1280.0, 800.0)
        .min_inner_size(720.0, 480.0)
        .build()?;
    Ok(())
}

/// First command-line argument that is not a flag, resolved against `cwd`.
fn path_arg(args: &[String], cwd: &Path) -> Option<PathBuf> {
    args.iter().skip(1).find(|a| !a.starts_with('-')).map(|a| {
        let p = PathBuf::from(a.trim_matches('"'));
        if p.is_absolute() { p } else { cwd.join(p) }
    })
}

/// A second launch (`fennec <path>`, Explorer menu) lands here.
fn on_second_instance(app: &AppHandle, args: Vec<String>, cwd: String) {
    let Some(path) = path_arg(&args, Path::new(&cwd)) else {
        let _ = open_window(app, None);
        return;
    };
    let root = if path.is_file() {
        path.parent().map(Path::to_path_buf)
    } else {
        Some(path.clone())
    };
    if let Some(label) = root.and_then(|r| app.state::<Sessions>().window_for_root(&r)) {
        commands::focus(app, &label);
        return;
    }
    let _ = open_window(app, Some(path));
}

pub fn run() {
    let started = std::time::Instant::now();
    let store = fennec_settings::Store::system().expect("no config directory for this user");
    let first_run = !store.settings_path().exists();
    let core = Arc::new(AppCore::new(store));
    if first_run {
        // The Explorer entry is added by the installer (its own prompt) and
        // toggled in Settings; nothing to do here but write the defaults.
        core.persist_modules();
    }

    let cli_path = path_arg(
        &std::env::args().collect::<Vec<_>>(),
        &std::env::current_dir().unwrap_or_default(),
    );
    if let Some(p) = cli_path {
        core.pending_open
            .lock()
            .expect("pending")
            .insert("main".into(), p);
    }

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
                window
                    .app_handle()
                    .state::<Sessions>()
                    .remove(window.label());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::subscribe,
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
            commands::forget_recent,
            commands::set_context_menu,
            commands::unreal_open_asset,
            commands::unreal_live_coding,
            commands::unreal_focus_editor,
            commands::unreal_regenerate,
            commands::unreal_clean_plan,
            commands::unreal_clean,
            commands::unreal_enable_remote,
            mcp::mcp_info,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Fennec");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_arg_skips_flags_and_resolves_relative() {
        let cwd = Path::new("/work");
        let args = vec!["fennec".into(), "--flag".into(), "Game".into()];
        assert_eq!(path_arg(&args, cwd), Some(PathBuf::from("/work/Game")));
        assert_eq!(path_arg(&["fennec".into()], cwd), None);
    }
}

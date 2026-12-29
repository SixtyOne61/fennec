//! Window, project, settings and modules commands.

use super::{Core, Sessions, session};
use crate::core::AppCore;
use crate::events::UiEvent;
use crate::session::OpenedProject;
use fennec_core::{ModuleManifest, Resolution, SettingField, resolve_open_path};
use fennec_settings::{Layout, RecentProject, Settings, external_editor_command};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, State, WebviewWindow};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ModuleView {
    manifest: ModuleManifest,
    enabled: bool,
    schema: Vec<SettingField>,
    #[cfg_attr(test, ts(type = "Record<string, unknown>"))]
    values: Map<String, Value>,
}

fn module_views(core: &AppCore) -> Vec<ModuleView> {
    let r = core.registry.lock().expect("registry");
    r.manifests()
        .into_iter()
        .map(|(manifest, enabled, schema)| {
            let values = r.settings(manifest.id).cloned().unwrap_or_default();
            ModuleView {
                manifest,
                enabled,
                schema,
                values,
            }
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Bootstrap {
    version: &'static str,
    platform: &'static str,
    settings: Settings,
    keybindings: BTreeMap<String, String>,
    /// The shipped keybindings, for Settings' "Reset".
    default_keybindings: BTreeMap<String, String>,
    modules: Vec<ModuleView>,
    recent: Vec<RecentProject>,
    pending_path: Option<PathBuf>,
    context_menu: bool,
}

#[tauri::command]
pub fn bootstrap(window: WebviewWindow, core: Core) -> Bootstrap {
    let settings = core.settings.lock().expect("settings").clone();
    Bootstrap {
        version: env!("CARGO_PKG_VERSION"),
        platform: std::env::consts::OS,
        keybindings: settings.effective_keybindings(),
        default_keybindings: fennec_settings::default_keybindings(),
        settings,
        modules: module_views(&core),
        recent: core.store.recent_projects(),
        pending_path: core
            .pending_open
            .lock()
            .expect("pending")
            .remove(window.label()),
        context_menu: crate::context_menu::is_registered(),
    }
}

/// The files the command line asked this window to show. Called once its
/// project is open, then on each `open-at` event.
#[tauri::command]
pub fn take_gotos(window: WebviewWindow, core: Core) -> Vec<crate::cli::Goto> {
    core.opening.lock().expect("opening").remove(window.label());
    core.pending_goto
        .lock()
        .expect("pending")
        .remove(window.label())
        .unwrap_or_default()
}

#[tauri::command]
pub fn subscribe(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    channel: Channel<Vec<UiEvent>>,
) {
    session(&window, &core, &sessions).bus.subscribe(channel);
}

#[tauri::command]
pub fn resolve_path(core: Core, path: PathBuf) -> Result<Resolution, String> {
    let resolution = resolve_open_path(&path, &core.providers()).map_err(|e| e.to_string())?;
    // A folder with several candidates: reuse the user's previous choice.
    if let Resolution::Choose { candidates } = &resolution
        && let Some(chosen) = core.store.project_state(&path).chosen_file
        && let Some(c) = candidates.iter().find(|c| c.file == chosen)
    {
        return Ok(Resolution::Project {
            candidate: c.clone(),
        });
    }
    Ok(resolution)
}

#[tauri::command]
pub fn open_project(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    file: PathBuf,
    provider: String,
    folder: Option<PathBuf>,
) -> Result<OpenedProject, String> {
    let p = core
        .providers()
        .into_iter()
        .find(|p| p.id() == provider)
        .ok_or_else(|| format!("module `{provider}` is disabled"))?;
    let project = p.load(&file).map_err(|e| e.to_string())?;
    if let Some(folder) = folder {
        let mut st = core.store.project_state(&folder);
        st.chosen_file = Some(file.clone());
        let _ = core.store.save_project_state(&folder, &st);
    }
    let opened = session(&window, &core, &sessions).open(project);
    let _ = core.store.touch_recent(RecentProject {
        path: file,
        name: opened.info.name.clone(),
        provider,
        last_opened: crate::session::now_ms(),
    });
    let _ = window.set_title(&format!("{} — Fennec", opened.info.name));
    Ok(opened)
}

/// Opens a folder with no project file. Returns its saved layout.
#[tauri::command]
pub fn open_plain_folder(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    root: PathBuf,
) -> Layout {
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let _ = window.set_title(&format!("{name} — Fennec"));
    session(&window, &core, &sessions).open_plain(root)
}

#[tauri::command]
pub fn open_in_new_window(app: AppHandle, path: PathBuf) -> Result<(), String> {
    crate::open_window(&app, Some(path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn close_project(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    sessions.replace(window.label(), &core);
    let _ = window.set_title("Fennec");
}

#[tauri::command]
pub fn set_layout(window: WebviewWindow, core: Core, sessions: State<Sessions>, layout: Layout) {
    session(&window, &core, &sessions).set_layout(layout);
}

/// Finds `program` in PATH, including `.cmd` / `.bat` shims on Windows
/// (`code` is `code.cmd`), which `Command` does not resolve by itself.
fn which(program: &str) -> PathBuf {
    let p = Path::new(program);
    if p.components().count() > 1 {
        return p.to_path_buf();
    }
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .flat_map(|dir| exts.iter().map(move |e| dir.join(format!("{program}{e}"))))
        .find(|c| c.is_file())
        .unwrap_or_else(|| p.to_path_buf())
}

#[tauri::command]
pub fn open_external(
    core: Core,
    path: PathBuf,
    line: Option<u32>,
    column: Option<u32>,
) -> Result<(), String> {
    let editor = core
        .settings
        .lock()
        .expect("settings")
        .general
        .external_editor
        .clone();
    let (program, args) = external_editor_command(&editor, &path, line.unwrap_or(1), column)
        .ok_or("no external editor configured")?;
    let mut cmd = std::process::Command::new(which(&program));
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW for .cmd shims
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot start {program}: {e}"))
}

#[tauri::command]
pub fn set_module_enabled(
    core: Core,
    sessions: State<Sessions>,
    id: String,
    enabled: bool,
) -> Result<Vec<ModuleView>, String> {
    core.registry
        .lock()
        .expect("registry")
        .set_enabled(&id, enabled)
        .map_err(|e| e.to_string())?;
    core.persist_modules();
    if id == fennec_index::MODULE_ID {
        for s in sessions.all() {
            s.sync_index();
        }
    }
    if id == fennec_debug::MODULE_ID {
        for s in sessions.all() {
            if enabled {
                // On: the saved breakpoints of the project.
                s.debug_load();
            } else {
                // Off: no session, no breakpoints in memory (ADR-0002); the
                // saved ones stay for the next time.
                s.debug_module_off();
            }
        }
    }
    if id == fennec_ai::MODULE_ID {
        core.sync_ai_runtime();
        // Before the clean-up: the store must be closed to be deleted.
        for s in sessions.all() {
            s.sync_semantic();
        }
        // Enabling is the consent to download what the checked options
        // need; disabling deletes the whole `ai` folder.
        core.sync_ai(enabled);
    }
    Ok(module_views(&core))
}

#[tauri::command]
pub fn set_module_setting(
    core: Core,
    sessions: State<Sessions>,
    id: String,
    key: String,
    value: Value,
) -> Result<Value, String> {
    let v = core
        .registry
        .lock()
        .expect("registry")
        .set_setting(&id, &key, value)
        .map_err(|e| e.to_string())?;
    core.persist_modules();
    core.sync_unreal_options();
    if id == fennec_index::MODULE_ID {
        for s in sessions.all() {
            s.sync_index();
        }
    }
    if id == fennec_ai::MODULE_ID {
        core.sync_ai_runtime();
        for s in sessions.all() {
            s.sync_semantic();
        }
    }
    if id == fennec_ai::MODULE_ID
        && (key == fennec_ai::settings::SEMANTIC_SEARCH || key == fennec_ai::settings::EXPLANATIONS)
    {
        // Checked: download what it needs. Unchecked: delete what no
        // option needs any more.
        core.sync_ai(v == Value::Bool(true));
    }
    if id == fennec_ai::MODULE_ID && key == fennec_ai::settings::CUSTOM_ENDPOINT {
        // A custom endpoint replaces the pinned LLM (its files go); clearing
        // it with explanations checked brings the pinned LLM back.
        let back =
            core.ai_options().explanations && v.as_str().is_some_and(|e| e.trim().is_empty());
        core.sync_ai(back);
    }
    Ok(v)
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    core: Core,
    sessions: State<Sessions>,
    settings: Settings,
) -> Result<(), String> {
    let (old_files, old_mcp) = {
        let s = core.settings.lock().expect("settings");
        (s.files.clone(), s.general.mcp)
    };
    let new_files = settings.files.clone();
    let new_mcp = settings.general.mcp;
    core.save_settings(settings)?;
    if new_mcp != old_mcp {
        crate::mcp::sync(&app);
    }
    // Exclusions apply to every open window at once.
    if new_files != old_files {
        for s in sessions.all() {
            s.set_file_exclusions(&new_files.exclude, &new_files.fuzzy_exclude);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn export_settings(core: Core, path: PathBuf) -> Result<(), String> {
    std::fs::write(&path, core.export_settings()?).map_err(|e| format!("{}: {e}", path.display()))
}

/// Checks the shared settings file `path` and lists the custom commands it
/// brings, for the confirmation. Nothing is applied.
#[tauri::command]
pub fn import_settings_commands(core: Core, path: PathBuf) -> Result<Vec<String>, String> {
    let (old, new) = core.read_import(&path)?;
    Ok(fennec_settings::share::new_commands(&old, &new))
}

/// Sent to every window after an import: they read the settings again.
const SETTINGS_IMPORTED_EVENT: &str = "settings-imported";

/// Applies the shared settings file `path` to every window. Returns where
/// the previous settings were copied.
#[tauri::command]
pub fn import_settings(
    app: AppHandle,
    core: Core,
    sessions: State<Sessions>,
    path: PathBuf,
) -> Result<Option<PathBuf>, String> {
    let debug_on = || {
        let registry = core.registry.lock().expect("registry");
        registry.is_enabled(fennec_debug::MODULE_ID)
    };
    let (old, new) = core.read_import(&path)?;
    let files = (new.files != old.files).then(|| new.files.clone());
    let debug_before = debug_on();
    let backup = core.apply_import(new)?;
    let debug_after = debug_on();
    for s in sessions.all() {
        if let Some(files) = &files {
            s.set_file_exclusions(&files.exclude, &files.fuzzy_exclude);
        }
        s.sync_index();
        // As in `set_module_enabled`.
        match (debug_before, debug_after) {
            (false, true) => s.debug_load(),
            (true, false) => s.debug_module_off(),
            _ => {}
        }
    }
    let _ = app.emit(SETTINGS_IMPORTED_EVENT, ());
    Ok(backup)
}

#[tauri::command]
pub fn forget_recent(core: Core, path: PathBuf) -> Result<Vec<RecentProject>, String> {
    core.store.forget_recent(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_context_menu(core: Core, enabled: bool, label: String) -> Result<bool, String> {
    crate::context_menu::set(enabled, &label).map_err(|e| e.to_string())?;
    let mut s = core.settings.lock().expect("settings").clone();
    s.general.context_menu = enabled;
    core.save_settings(s)?;
    Ok(crate::context_menu::is_registered())
}

/// Shows a file or folder selected in Windows Explorer.
#[tauri::command]
pub fn reveal_in_explorer(path: PathBuf) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("{}: not found", path.display()));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // `/select,"<path>"` must reach Explorer unquoted as a whole; Windows
        // paths cannot contain `"`.
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("cannot start Explorer: {e}"))
    }
    #[cfg(not(windows))]
    {
        let dir = if path.is_dir() {
            path.as_path()
        } else {
            path.parent().unwrap_or(&path)
        };
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Opens `%LOCALAPPDATA%\Fennec\logs` in Windows Explorer.
#[tauri::command]
pub fn open_logs_folder() -> Result<(), String> {
    let dir = crate::logging::logs_dir().ok_or("no local data folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    #[cfg(windows)]
    let program = "explorer.exe";
    #[cfg(not(windows))]
    let program = "xdg-open";
    std::process::Command::new(program)
        .arg(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot open {}: {e}", dir.display()))
}

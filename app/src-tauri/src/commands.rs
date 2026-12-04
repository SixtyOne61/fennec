//! IPC commands called by the frontend.

use crate::core::AppCore;
use crate::events::UiEvent;
use crate::session::{OpenedProject, Outcome, Session};
use fennec_core::{
    Action, ModuleManifest, Resolution, RunMode, Selection, SettingField, resolve_open_path,
};
use fennec_diagnostics::{Problem, ProblemSource};
use fennec_settings::{Layout, RecentProject, Settings, external_editor_command};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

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

type Core<'a> = State<'a, Arc<AppCore>>;

fn session(window: &WebviewWindow, core: &Core, sessions: &State<Sessions>) -> Arc<Session> {
    sessions.get(window.label(), core)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleView {
    manifest: ModuleManifest,
    enabled: bool,
    schema: Vec<SettingField>,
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
pub struct Bootstrap {
    version: &'static str,
    platform: &'static str,
    settings: Settings,
    keybindings: BTreeMap<String, String>,
    modules: Vec<ModuleView>,
    recent: Vec<RecentProject>,
    pending_path: Option<PathBuf>,
    pending_goto: Option<crate::cli::Goto>,
    context_menu: bool,
}

#[tauri::command]
pub fn bootstrap(window: WebviewWindow, core: Core) -> Bootstrap {
    let settings = core.settings.lock().expect("settings").clone();
    Bootstrap {
        version: env!("CARGO_PKG_VERSION"),
        platform: std::env::consts::OS,
        keybindings: settings.effective_keybindings(),
        settings,
        modules: module_views(&core),
        recent: core.store.recent_projects(),
        pending_path: core
            .pending_open
            .lock()
            .expect("pending")
            .remove(window.label()),
        pending_goto: core
            .pending_goto
            .lock()
            .expect("pending")
            .remove(window.label()),
        context_menu: crate::context_menu::is_registered(),
    }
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
    session(&window, &core, &sessions).shutdown();
    sessions.remove(window.label());
    let _ = window.set_title("Fennec");
}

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
pub fn set_layout(window: WebviewWindow, core: Core, sessions: State<Sessions>, layout: Layout) {
    session(&window, &core, &sessions).set_layout(layout);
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

#[derive(Serialize)]
pub struct FileContent {
    content: String,
    truncated: bool,
}

const MAX_VIEW_BYTES: usize = 4 * 1024 * 1024;

#[tauri::command]
pub fn read_text_file(path: PathBuf) -> Result<FileContent, String> {
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let truncated = bytes.len() > MAX_VIEW_BYTES;
    let slice = &bytes[..bytes.len().min(MAX_VIEW_BYTES)];
    if slice.iter().take(8000).any(|&b| b == 0) {
        return Err("binary file".into());
    }
    let content = String::from_utf8_lossy(slice)
        .trim_start_matches('\u{feff}')
        .to_string();
    Ok(FileContent { content, truncated })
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

/// Install state of the `ai` module: each option ready or not, bytes to
/// download or freed, the download in progress. Updates come as
/// `ai-install` events.
#[tauri::command]
pub fn ai_install_status(core: Core) -> fennec_ai::InstallStatus {
    core.ai.status()
}

/// Downloads what the checked options miss (after a failure or a cancel,
/// or a new pinned version).
#[tauri::command]
pub fn ai_download(core: Core) {
    core.sync_ai(true);
}

/// Stops the download in progress; it resumes where it stopped next time.
#[tauri::command]
pub fn ai_cancel_download(core: Core) {
    core.ai.cancel();
}

/// What the local AI model is doing now (loaded in memory or not); later
/// changes come as `ai-runtime` events.
#[tauri::command]
pub fn ai_runtime_status(core: Core) -> crate::core::AiRuntimeEvent {
    core.ai_runtime_state()
}

/// Kills the `llama-server` processes started by Fennec, which gives back
/// their RAM and VRAM; the next request loads the model again.
#[tauri::command]
pub fn ai_stop_servers(core: Core) {
    core.stop_ai_servers();
}

/// Progress of the symbol index of this window's project; `None` when the
/// `index` module is off.
#[tauri::command]
pub fn index_status(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
) -> Option<fennec_index::IndexStatus> {
    session(&window, &core, &sessions).index_status()
}

/// A symbol of the index as the window shows it; `path` is relative to the
/// project root, `/`-separated; `column` is 0-based.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexSymbol {
    /// Relative to the project root, or to the engine root when `engine`.
    path: String,
    /// The same, absolute.
    absolute: String,
    name: String,
    qualified_name: String,
    kind: &'static str,
    container: String,
    line: u32,
    column: u32,
    is_definition: bool,
    engine: bool,
}

impl IndexSymbol {
    /// `roots`: the project root and the engine root, as `index_roots` gives.
    fn new(h: fennec_index::SymbolHit, roots: &(PathBuf, Option<PathBuf>)) -> Self {
        let root = if h.engine {
            roots.1.as_ref()
        } else {
            Some(&roots.0)
        };
        let absolute = root
            .map(|r| r.join(&h.file).to_string_lossy().into_owned())
            .unwrap_or_else(|| h.file.clone());
        Self {
            absolute,
            path: h.file,
            name: h.symbol.name,
            qualified_name: h.symbol.qualified_name,
            kind: h.symbol.kind.as_str(),
            container: h.symbol.container,
            line: h.symbol.line,
            column: h.symbol.column,
            is_definition: h.symbol.is_definition,
            engine: h.engine,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexDefinitions {
    candidates: Vec<IndexSymbol>,
    /// Jump to the first one without asking.
    decisive: bool,
}

/// Go to definition: where `name` (with `qualifier`, the scope written
/// before it) used in `file` may be defined. `None`: the index is off.
#[tauri::command]
pub async fn index_definitions(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    file: PathBuf,
    name: String,
    qualifier: String,
) -> Result<Option<IndexDefinitions>, String> {
    let s = session(&window, &core, &sessions);
    let found = tauri::async_runtime::spawn_blocking(move || {
        let found = s.index_definitions(&file, &name, &qualifier)?;
        Some((found, s.index_roots()?))
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(found.map(|(d, roots)| IndexDefinitions {
        candidates: d
            .candidates
            .into_iter()
            .map(|h| IndexSymbol::new(h, &roots))
            .collect(),
        decisive: d.decisive,
    }))
}

#[derive(Serialize)]
pub struct LocalDeclaration {
    line: u32,
    column: u32,
}

/// Where the local variable or parameter `name` used at (`line` from 1,
/// `column` in characters) of `file` is declared; `None` when it is not one.
#[tauri::command]
pub async fn index_local_declaration(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    file: PathBuf,
    name: String,
    line: u32,
    column: u32,
) -> Result<Option<LocalDeclaration>, String> {
    let s = session(&window, &core, &sessions);
    let found = tauri::async_runtime::spawn_blocking(move || {
        s.index_local_declaration(&file, &name, line, column)
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(found.map(|d| LocalDeclaration {
        line: d.line,
        column: d.column,
    }))
}

/// The file an `#include` of `file` means (absolute path; an engine header
/// when those are indexed), if the index knows it.
#[tauri::command]
pub async fn index_resolve_include(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    file: PathBuf,
    include: String,
) -> Result<Option<String>, String> {
    let s = session(&window, &core, &sessions);
    tauri::async_runtime::spawn_blocking(move || {
        s.index_resolve_include(&file, &include)
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())
}

/// A line of the project that includes a file.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IncludeView {
    /// Relative to the project root, `/`-separated.
    path: String,
    line: u32,
    /// The include as written.
    include: String,
}

/// Header/source toggle: the counterparts of `file` (relative paths, best
/// first).
#[tauri::command]
pub async fn index_counterparts(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    file: PathBuf,
) -> Result<Vec<String>, String> {
    let s = session(&window, &core, &sessions);
    tauri::async_runtime::spawn_blocking(move || s.index_counterparts(&file))
        .await
        .map_err(|e| e.to_string())
}

/// Who includes this file. `None`: the index is off.
#[tauri::command]
pub async fn index_who_includes(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    file: PathBuf,
) -> Result<Option<Vec<IncludeView>>, String> {
    let s = session(&window, &core, &sessions);
    let found = tauri::async_runtime::spawn_blocking(move || s.index_who_includes(&file))
        .await
        .map_err(|e| e.to_string())?;
    Ok(found.map(|refs| {
        refs.into_iter()
            .map(|r| IncludeView {
                path: r.file,
                line: r.line,
                include: r.include,
            })
            .collect()
    }))
}

/// A Ctrl+T result.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexSymbolMatch {
    symbol: IndexSymbol,
    /// Matched character positions in the qualified name.
    indices: Vec<u32>,
}

/// Opens the Ctrl+T matching state; returns the number of symbols.
#[tauri::command]
pub async fn index_symbols_open(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
) -> Result<usize, String> {
    let s = session(&window, &core, &sessions);
    tauri::async_runtime::spawn_blocking(move || s.symbols_open())
        .await
        .map_err(|e| e.to_string())?
}

/// Best symbols for `query` (fuzzy, on the qualified name).
#[tauri::command]
pub async fn index_symbols_query(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    query: String,
) -> Result<Vec<IndexSymbolMatch>, String> {
    let s = session(&window, &core, &sessions);
    let (found, roots) =
        tauri::async_runtime::spawn_blocking(move || (s.symbols_query(&query), s.index_roots()))
            .await
            .map_err(|e| e.to_string())?;
    let Some(roots) = roots else {
        return Ok(Vec::new());
    };
    Ok(found
        .into_iter()
        .map(|m| IndexSymbolMatch {
            symbol: IndexSymbol::new(m.hit, &roots),
            indices: m.indices,
        })
        .collect())
}

/// Frees the Ctrl+T matching state.
#[tauri::command]
pub fn index_symbols_close(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    session(&window, &core, &sessions).symbols_close();
}

/// A row of a file outline.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineView {
    /// Name with the scopes shown by indentation left out.
    label: String,
    kind: &'static str,
    line: u32,
    column: u32,
    depth: u32,
    is_definition: bool,
}

/// The outline of `file`. `None`: the index is off.
#[tauri::command]
pub async fn index_outline(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    file: PathBuf,
) -> Result<Option<Vec<OutlineView>>, String> {
    let s = session(&window, &core, &sessions);
    let found = tauri::async_runtime::spawn_blocking(move || s.index_outline(&file))
        .await
        .map_err(|e| e.to_string())?;
    Ok(found.map(|entries| {
        entries
            .into_iter()
            .map(|e| OutlineView {
                label: e.label,
                kind: e.symbol.kind.as_str(),
                line: e.symbol.line,
                column: e.symbol.column,
                depth: e.depth,
                is_definition: e.symbol.is_definition,
            })
            .collect()
    }))
}

/// Progress of the semantic search vectors of this window's project; `None`
/// when they are off (no index, or the `ai` option unchecked).
#[tauri::command]
pub fn semantic_status(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
) -> Option<fennec_ai::SemanticStatus> {
    session(&window, &core, &sessions)
        .semantic()
        .map(|p| p.status())
}

/// Semantic search in this window's project: the 50 closest chunks, best
/// first. Loads the embedding model if needed.
#[tauri::command]
pub async fn semantic_search(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    query: String,
) -> Result<Vec<fennec_ai::SemanticHit>, String> {
    let pipeline = session(&window, &core, &sessions)
        .semantic()
        .ok_or("semantic search is off")?;
    tauri::async_runtime::spawn_blocking(move || pipeline.search(&query))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// "Prepare semantic search": the first pass (or its resumption).
#[tauri::command]
pub fn semantic_prepare(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    if let Some(p) = session(&window, &core, &sessions).semantic() {
        p.prepare();
    }
}

/// "Rebuild semantic search": deletes the vectors and starts again.
#[tauri::command]
pub fn semantic_rebuild(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    if let Some(p) = session(&window, &core, &sessions).semantic() {
        p.rebuild();
    }
}

/// Stops the pass after the current batch; "Prepare" resumes it.
#[tauri::command]
pub fn semantic_cancel(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    if let Some(p) = session(&window, &core, &sessions).semantic() {
        p.cancel();
    }
}

/// What to explain, as the window sends it.
#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExplainTarget {
    /// The definition at `line` of `file` (cursor or outline). `file`, here
    /// and below: relative to the project, or `Engine/...` for an engine
    /// header.
    Symbol {
        file: String,
        line: u32,
    },
    File {
        file: String,
    },
    /// An error or a log line, as text.
    Error {
        message: String,
    },
    /// The viewer's selection, as whole lines (from 1).
    #[serde(rename_all = "camelCase")]
    Selection {
        file: String,
        start_line: u32,
        end_line: u32,
    },
    /// A question about the project: answered from the chunks semantic
    /// search ranks best for it.
    Question {
        text: String,
    },
}

/// Event of an explanation, sent to the window that asked (`ai-explain`).
/// `id` is the one the window gave: events of an older request are ignored.
#[derive(Serialize, Clone)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum ExplainEvent {
    /// The context is built and the model is being asked.
    #[serde(rename_all = "camelCase")]
    Started {
        id: u64,
        kind: fennec_ai::explain::TargetKind,
        title: String,
        /// The context was cut to fit the budget.
        truncated: bool,
        /// Where cited `Engine/...` paths are (the folder that contains
        /// `Engine/`), while the engine headers are attached.
        engine_root: Option<PathBuf>,
    },
    /// A piece of the answer, in order.
    Token {
        id: u64,
        text: String,
    },
    Done {
        id: u64,
    },
    Cancelled {
        id: u64,
    },
    /// `code`: `explanationsOff` (the option is unchecked: offer the
    /// download), `notInstalled` (the model is not downloaded yet),
    /// `noContext` (nothing to explain there), `invalidEndpoint`, `failed`.
    Error {
        id: u64,
        code: &'static str,
        message: String,
    },
}

const EXPLAIN_EVENT: &str = "ai-explain";

/// Explains a symbol, a file, a selection or an error of this window's
/// project, or answers a question about it from semantic search (or of the engine headers attached to its index): answers
/// with `ai-explain` events, the answer streaming as `token` events. A
/// request cancels the one before it (one answer at a time, no history).
#[tauri::command]
pub fn explain(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    id: u64,
    target: ExplainTarget,
    lang: String,
) {
    let session = session(&window, &core, &sessions);
    let core = core.inner().clone();
    let token = fennec_ai::explain::CancelToken::default();
    if let Some((_, previous)) = core
        .explanation
        .lock()
        .expect("explanation")
        .replace((id, token.clone()))
    {
        previous.cancel();
    }
    let spawned = std::thread::Builder::new()
        .name("fennec-explain".into())
        .spawn({
            let window = window.clone();
            move || {
                let send = |event: ExplainEvent| {
                    let _ = window.emit(EXPLAIN_EVENT, event);
                };
                run_explanation(&core, &session, id, target, &lang, &token, &send);
                let mut current = core.explanation.lock().expect("explanation");
                if current.as_ref().is_some_and(|(i, _)| *i == id) {
                    *current = None;
                }
            }
        });
    if let Err(e) = spawned {
        let _ = window.emit(
            EXPLAIN_EVENT,
            ExplainEvent::Error {
                id,
                code: "failed",
                message: e.to_string(),
            },
        );
    }
}

fn run_explanation(
    core: &AppCore,
    session: &Session,
    id: u64,
    target: ExplainTarget,
    lang: &str,
    token: &fennec_ai::explain::CancelToken,
    send: &dyn Fn(ExplainEvent),
) {
    use fennec_ai::explain::{
        Backend, ExplainError, Explainer, Lang, Outcome, ProjectCode, Target,
    };
    let fail =
        |code: &'static str, message: String| send(ExplainEvent::Error { id, code, message });
    let options = core.ai_options();
    let module_on = core
        .registry
        .lock()
        .expect("registry")
        .is_enabled(fennec_ai::MODULE_ID);
    if !module_on || !options.explanations {
        return fail("explanationsOff", "explanations are off".into());
    }
    let backend = if options.custom_endpoint.is_empty() {
        Backend::Local(core.ai_llm.clone())
    } else {
        match fennec_ai::explain::CustomEndpoint::parse(
            &options.custom_endpoint,
            &options.custom_endpoint_model,
        ) {
            Ok(e) => Backend::Custom(e),
            Err(e) => return fail("invalidEndpoint", e.to_string()),
        }
    };
    let (Some(files), Some(index)) = (session.project_files(), session.index()) else {
        return fail("noContext", "the project is not indexed".into());
    };
    let target = match target {
        ExplainTarget::Symbol { file, line } => Target::Symbol { file, line },
        ExplainTarget::File { file } => Target::File { file },
        ExplainTarget::Error { message } => Target::Error { message },
        ExplainTarget::Selection {
            file,
            start_line,
            end_line,
        } => Target::Selection {
            file,
            start_line,
            end_line,
        },
        ExplainTarget::Question { text } => {
            let Some(semantic) = session.semantic() else {
                return fail("noContext", "semantic search is off".into());
            };
            let hits = match semantic.search(&text) {
                Ok(hits) => hits,
                Err(e) => return fail("failed", e.to_string()),
            };
            if hits.is_empty() {
                return fail(
                    "noContext",
                    "semantic search found nothing for this question".into(),
                );
            }
            if token.is_cancelled() {
                return send(ExplainEvent::Cancelled { id });
            }
            let passages = hits
                .iter()
                .take(fennec_ai::explain::QUESTION_PASSAGES)
                .map(fennec_ai::explain::Passage::from)
                .collect();
            Target::Question { text, passages }
        }
    };
    let engine_root = index.engine().map(|e| e.root().to_path_buf());
    let context = match fennec_ai::explain::build(&ProjectCode::new(files, index), &target) {
        Ok(c) => c,
        Err(e) => return fail("noContext", e.to_string()),
    };
    send(ExplainEvent::Started {
        id,
        kind: context.kind,
        title: context.title.clone(),
        truncated: context.truncated,
        engine_root,
    });
    let explainer = Explainer::new(backend);
    let result = explainer.explain(&context, Lang::from_tag(lang), token, &mut |text| {
        send(ExplainEvent::Token {
            id,
            text: text.to_string(),
        });
    });
    match result {
        Ok(Outcome::Finished) => send(ExplainEvent::Done { id }),
        Ok(Outcome::Cancelled) => send(ExplainEvent::Cancelled { id }),
        Err(ExplainError::Runtime(fennec_ai::RuntimeError::NotInstalled)) => {
            fail(
                "notInstalled",
                "the explanation model is not downloaded".into(),
            );
        }
        // Stopped on purpose (the option was unchecked, or "Stop" in the status bar).
        Err(ExplainError::Runtime(fennec_ai::RuntimeError::Stopped)) => {
            send(ExplainEvent::Cancelled { id })
        }
        Err(e) => fail("failed", e.to_string()),
    }
}

/// Stops the explanation being generated, if any.
#[tauri::command]
pub fn explain_cancel(core: Core) {
    if let Some((_, token)) = core.explanation.lock().expect("explanation").as_ref() {
        token.cancel();
    }
}

/// "Rebuild index": empties the database and indexes the project again.
#[tauri::command]
pub fn index_rebuild(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    if let Some(index) = session(&window, &core, &sessions).index() {
        index.rebuild();
    }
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

// ---------------------------------------------------------- quick open

/// A Ctrl+P result.
#[derive(Serialize)]
pub struct FuzzyResult {
    /// Relative to the project root, `/`-separated.
    path: String,
    /// Matched character positions in `path`.
    indices: Vec<u32>,
    recent: bool,
}

/// Opens the Ctrl+P matching state (walks the project on first use, off
/// the main thread). Returns the number of files searched.
#[tauri::command]
pub async fn fuzzy_open(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
) -> Result<usize, String> {
    let s = session(&window, &core, &sessions);
    tauri::async_runtime::spawn_blocking(move || s.fuzzy_open())
        .await
        .map_err(|e| e.to_string())?
}

/// Best matches for `query` on the relative path; empty query: recent files.
#[tauri::command]
pub async fn fuzzy_query(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    query: String,
) -> Result<Vec<FuzzyResult>, String> {
    let s = session(&window, &core, &sessions);
    let matches = tauri::async_runtime::spawn_blocking(move || s.fuzzy_query(&query))
        .await
        .map_err(|e| e.to_string())?;
    Ok(matches
        .into_iter()
        .map(|m| FuzzyResult {
            path: m.path,
            indices: m.indices,
            recent: m.recent,
        })
        .collect())
}

/// Frees the Ctrl+P matching state.
#[tauri::command]
pub fn fuzzy_close(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    session(&window, &core, &sessions).fuzzy_close();
}

/// A file was opened in the viewer: ranked first by Ctrl+P from now on.
#[tauri::command]
pub fn record_recent_file(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    path: PathBuf,
) {
    session(&window, &core, &sessions).record_recent_file(&path);
}

// --------------------------------------------------------------- files

/// One entry of a folder listed for the tree.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeEntry {
    name: String,
    is_dir: bool,
    /// Shown dimmed; never searched.
    excluded: bool,
    /// OneDrive placeholder not stored locally: never read it implicitly.
    cloud_only: bool,
}

/// Lists one folder of the open project for the tree (`path` relative to
/// the root, `/`-separated, empty for the root). Starts forwarding watch
/// events (`filesChanged`). Runs off the main thread: a big folder on a
/// slow disk must not freeze the window.
#[tauri::command]
pub async fn files_list_folder(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    path: String,
) -> Result<Vec<TreeEntry>, String> {
    let s = session(&window, &core, &sessions);
    let entries = tauri::async_runtime::spawn_blocking(move || s.list_folder(&path))
        .await
        .map_err(|e| e.to_string())??;
    Ok(entries
        .into_iter()
        .map(|e| TreeEntry {
            name: e.name,
            is_dir: e.is_dir,
            excluded: e.excluded,
            cloud_only: e.cloud_only,
        })
        .collect())
}

/// Starts text search `id` in the open project, cancelling the previous
/// one. Fails at once on an invalid pattern or glob; results come as
/// `searchResults` events, then `searchDone`.
#[tauri::command]
pub fn files_search(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    id: u64,
    query: crate::search::QueryArgs,
) -> Result<(), String> {
    crate::search::start(&session(&window, &core, &sessions), id, query)
}

/// Stops the running text search, if any.
#[tauri::command]
pub fn files_search_cancel(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    session(&window, &core, &sessions).searches.cancel();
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

// ------------------------------------------------------------ unreal module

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

/// Window label of the main window helper, used by `lib.rs`.
pub fn focus(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

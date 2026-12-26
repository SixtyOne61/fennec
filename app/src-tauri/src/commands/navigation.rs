//! Navigation commands: files, text search, quick open, the symbol index.

use super::{Core, Sessions, session};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{State, WebviewWindow};

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct FileContent {
    content: String,
    truncated: bool,
}

const MAX_VIEW_BYTES: usize = 4 * 1024 * 1024;

/// Also starts the project watcher: the viewer reads a file again when it
/// changes on disk (an agent's edit, a sync).
#[tauri::command]
pub fn read_text_file(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    path: PathBuf,
) -> Result<FileContent, String> {
    let s = session(&window, &core, &sessions);
    if s.project_root().is_some() {
        s.watch_files();
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let truncated = bytes.len() > MAX_VIEW_BYTES;
    let slice = &bytes[..bytes.len().min(MAX_VIEW_BYTES)];
    if slice.iter().take(8000).any(|&b| b == 0) {
        return Err(crate::errors::BINARY_FILE.into());
    }
    let content = String::from_utf8_lossy(slice)
        .trim_start_matches('\u{feff}')
        .to_string();
    Ok(FileContent { content, truncated })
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
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct IndexSymbol {
    /// Relative to the project root, or to the engine root when `engine`.
    path: String,
    /// The same, absolute.
    absolute: String,
    name: String,
    qualified_name: String,
    kind: fennec_index::SymbolKind,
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
            kind: h.symbol.kind,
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
#[cfg_attr(test, derive(ts_rs::TS))]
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
#[cfg_attr(test, derive(ts_rs::TS))]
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
#[cfg_attr(test, derive(ts_rs::TS))]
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
#[cfg_attr(test, derive(ts_rs::TS))]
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
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct OutlineView {
    /// Name with the scopes shown by indentation left out.
    label: String,
    kind: fennec_index::SymbolKind,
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
                kind: e.symbol.kind,
                line: e.symbol.line,
                column: e.symbol.column,
                depth: e.depth,
                is_definition: e.symbol.is_definition,
            })
            .collect()
    }))
}

/// "Rebuild index": empties the database and indexes the project again.
#[tauri::command]
pub fn index_rebuild(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    if let Some(index) = session(&window, &core, &sessions).index() {
        index.rebuild();
    }
}

// ---------------------------------------------------------- quick open

/// A Ctrl+P result.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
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
#[cfg_attr(test, derive(ts_rs::TS))]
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

//! Navigation part of a session: the project's files (tree, watcher,
//! exclusions), the symbol index and the engine headers attached to it, the
//! Ctrl+P / Ctrl+T pickers and the recently opened files.

use super::Session;
use crate::events::{FileChange, UiEvent};
use fennec_files::{
    ChangeKind, FolderEntry, FuzzyMatch, FuzzyPicker, MAX_RECENT_FILES, MAX_RESULTS, ProjectFiles,
    WatchEvent, touch_recent,
};
use fennec_index::{
    DefinitionQuery, Definitions, Index, IndexStatus, MAX_SYMBOL_RESULTS, OutlineEntry,
    SymbolMatch, SymbolPicker,
};
use fennec_unreal::UnrealProject;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

/// Engine header indexes in use, by database. Windows on projects of the
/// same engine build share one, so it is built once.
static ENGINE_INDEXES: Mutex<Option<HashMap<PathBuf, Weak<Index>>>> = Mutex::new(None);

#[derive(Default)]
pub(super) struct NavigationPart {
    state: Mutex<NavigationState>,
}

#[derive(Default)]
struct NavigationState {
    /// Files of the open project (tree, fuzzy search, text search). Created
    /// with the project, nothing read until used; closed with it.
    files: Option<Arc<ProjectFiles>>,
    /// Watch events are forwarded to the window (see `watch_files`).
    files_forwarded: bool,
    /// Recently opened files (relative), most recent first; saved in the
    /// project state.
    recent_files: Vec<String>,
    /// Ctrl+P matching state while the quick open picker is shown.
    fuzzy: Option<Arc<Mutex<FuzzyPicker>>>,
    /// Bumped when the picker opens or closes: a picker built for an older
    /// opening is dropped instead of stored.
    fuzzy_generation: u64,
    /// Symbol index of the project, while the `index` module is on.
    index: Option<Arc<Index>>,
    /// Ctrl+T matching state while the symbol picker is shown.
    symbol_picker: Option<Arc<Mutex<SymbolPicker>>>,
    /// Like `fuzzy_generation`, for the symbol picker.
    symbol_generation: u64,
}

impl NavigationPart {
    fn st(&self) -> MutexGuard<'_, NavigationState> {
        self.state.lock().expect("navigation state")
    }
}

/// A watch event as sent to the window: paths relative to `root`.
fn files_event(root: &Path, e: &WatchEvent) -> UiEvent {
    match e {
        WatchEvent::Rescan => UiEvent::FilesChanged {
            changes: Vec::new(),
            rescan: true,
        },
        WatchEvent::Changes(changes) => UiEvent::FilesChanged {
            changes: changes
                .iter()
                .filter_map(|c| {
                    let rel = c.path.strip_prefix(root).ok()?;
                    let path = rel.to_str()?.replace('\\', "/");
                    if path.is_empty() {
                        return None;
                    }
                    let kind = match c.kind {
                        ChangeKind::Created => "created",
                        ChangeKind::Modified => "modified",
                        ChangeKind::Removed => "removed",
                    };
                    Some(FileChange { path, kind })
                })
                .collect(),
            rescan: false,
        },
    }
}

impl Session {
    // --------------------------------------------------------- open / close

    /// The files of a project (or folder) that just opened.
    pub(super) fn open_files(&self, root: &Path, recent_files: Vec<String>) {
        let files = self.new_project_files(root);
        let mut s = self.navigation.st();
        s.files = Some(files);
        s.recent_files = recent_files;
    }

    /// Drops the index and the pickers, closes the files.
    pub(super) fn navigation_close(&self) {
        let (files, had_index) = {
            let mut s = self.navigation.st();
            let had_index = s.index.take().is_some();
            s.files_forwarded = false;
            s.recent_files.clear();
            s.fuzzy = None;
            s.fuzzy_generation += 1;
            s.symbol_picker = None;
            s.symbol_generation += 1;
            (s.files.take(), had_index)
        };
        if let Some(files) = files {
            files.close();
        }
        if had_index {
            self.bus.send(UiEvent::IndexStatus { status: None });
        }
    }

    // --------------------------------------------------------------- files

    fn new_project_files(&self, root: &Path) -> Arc<ProjectFiles> {
        let f = self.core.settings.lock().expect("settings").files.clone();
        Arc::new(ProjectFiles::new(root, &f.exclude, &f.fuzzy_exclude))
    }

    /// Files of the open project, for the tree, fuzzy search and text
    /// search. `None` when no project or folder is open.
    pub fn project_files(&self) -> Option<Arc<ProjectFiles>> {
        self.navigation.st().files.clone()
    }

    /// Starts the project watcher (if not running) and forwards its events
    /// to the window as [`UiEvent::FilesChanged`]. Idempotent: every feature
    /// that shows files calls it on first use. A watcher that cannot start
    /// is logged once; features keep working without live updates.
    pub fn watch_files(&self) {
        let files = {
            let mut s = self.navigation.st();
            if s.files_forwarded {
                return;
            }
            s.files_forwarded = true;
            s.files.clone()
        };
        let Some(files) = files else { return };
        let bus = self.bus.clone();
        let root = files.root().to_path_buf();
        if let Err(e) = files.subscribe(move |e| bus.send(files_event(&root, e))) {
            log::warn!("{}: cannot watch files: {e}", files.root().display());
        }
    }

    /// Lists one folder of the project (`rel` relative to the root, `/` or
    /// `\` separated, empty for the root) and starts forwarding changes.
    pub fn list_folder(&self, rel: &str) -> Result<Vec<FolderEntry>, String> {
        let files = self.project_files().ok_or("no project")?;
        self.watch_files();
        files.list_folder(Path::new(rel)).map_err(|e| e.to_string())
    }

    /// New exclusion settings for the open project (Rescan follows).
    pub fn set_file_exclusions(&self, exclude: &[String], fuzzy_exclude: &[String]) {
        if let Some(files) = self.project_files() {
            files.set_exclusions(exclude, fuzzy_exclude);
        }
    }

    // --------------------------------------------------------------- index

    /// Starts, stops or reconfigures the symbol index to match the `index`
    /// module (on or off) and its settings, then the semantic pipeline,
    /// which follows the index. Called when a project opens and when the
    /// module changes.
    pub fn sync_index(&self) {
        let (enabled, options, engine_wanted) = {
            let registry = self.core.registry.lock().expect("registry");
            let values = registry
                .settings(fennec_index::MODULE_ID)
                .cloned()
                .unwrap_or_default();
            (
                registry.is_enabled(fennec_index::MODULE_ID),
                fennec_index::options_from(&values),
                fennec_index::engine_headers_wanted(&values),
            )
        };
        let (files, current) = {
            let s = self.navigation.st();
            (s.files.clone(), s.index.clone())
        };
        let Some(files) = files else { return };
        match (enabled, current) {
            (true, Some(index)) => {
                index.set_options(options);
                self.sync_engine(&index, engine_wanted);
            }
            (true, None) => {
                let Some(db) = fennec_index::project_database(files.root()) else {
                    log::warn!("no local data folder: the symbol index is off");
                    return;
                };
                let bus = self.bus.clone();
                // Unreal code never lives in `Content/`: walk only the code folders.
                let options = fennec_index::IndexOptions {
                    code_roots: self
                        .unreal()
                        .map(|_| fennec_index::unreal_code_roots(files.root())),
                    ..options
                };
                let started = Index::open(files.clone(), &db, options, move |status| {
                    bus.send(UiEvent::IndexStatus {
                        status: Some(status.clone()),
                    });
                });
                match started {
                    Ok(index) => {
                        let index = Arc::new(index);
                        self.navigation.st().index = Some(index.clone());
                        self.sync_engine(&index, engine_wanted);
                    }
                    Err(e) => {
                        log::warn!("{}: symbol index unavailable: {e}", files.root().display())
                    }
                }
            }
            (false, Some(_)) => {
                self.navigation.st().index = None;
                self.bus.send(UiEvent::IndexStatus { status: None });
            }
            (false, None) => {}
        }
        self.sync_semantic();
    }

    /// The folder that contains `Engine/` for an Unreal project.
    pub(super) fn engine_root(&self) -> Option<PathBuf> {
        self.project()?
            .as_any()
            .downcast_ref::<UnrealProject>()
            .map(|p| p.engine.root.clone())
    }

    /// Attaches (or detaches) the engine headers to `index`, to match the
    /// `engine_headers` setting. Only Unreal projects have an engine.
    fn sync_engine(&self, index: &Arc<Index>, wanted: bool) {
        let root = if wanted { self.engine_root() } else { None };
        match (root, index.engine()) {
            (Some(root), Some(current)) if current.root() == root => {}
            (Some(root), _) => {
                let Some(db) = fennec_index::engine_database(&root) else {
                    log::warn!("no local data folder: the engine headers are off");
                    return;
                };
                if let Some(dir) = db.parent() {
                    fennec_index::forget_other_builds(&root, dir);
                }
                let options = {
                    let registry = self.core.registry.lock().expect("registry");
                    fennec_index::options_from(
                        &registry
                            .settings(fennec_index::MODULE_ID)
                            .cloned()
                            .unwrap_or_default(),
                    )
                };
                // Progress goes out as the project index's status (which
                // carries the engine's).
                let (bus, project) = (self.bus.clone(), Arc::downgrade(index));
                let shared = {
                    let mut all = ENGINE_INDEXES.lock().expect("engine indexes");
                    let all = all.get_or_insert_with(HashMap::new);
                    match all.get(&db).and_then(Weak::upgrade) {
                        Some(found) => Ok(found),
                        None => Index::open_engine(&root, &db, options, move |_| {
                            if let Some(p) = project.upgrade() {
                                bus.send(UiEvent::IndexStatus {
                                    status: Some(p.status()),
                                });
                            }
                        })
                        .map(|opened| {
                            let opened = Arc::new(opened);
                            all.insert(db.clone(), Arc::downgrade(&opened));
                            opened
                        }),
                    }
                };
                match shared {
                    Ok(engine) => index.set_engine(Some(engine)),
                    Err(e) => log::warn!("{}: engine headers unavailable: {e}", root.display()),
                }
                self.bus.send(UiEvent::IndexStatus {
                    status: Some(index.status()),
                });
            }
            (None, Some(_)) => {
                // Dropping the last handle stops the indexing.
                index.set_engine(None);
                self.bus.send(UiEvent::IndexStatus {
                    status: Some(index.status()),
                });
            }
            (None, None) => {}
        }
    }

    /// Pauses parsing (a build runs), so it does not compete with it.
    pub(super) fn set_index_paused(&self, paused: bool) {
        if let Some(index) = self.index() {
            index.set_paused(paused);
        }
    }

    /// Where relative paths of the index resolve: the project, and the
    /// engine when its headers are attached.
    pub fn index_roots(&self) -> Option<(PathBuf, Option<PathBuf>)> {
        let project = self.project_files()?.root().to_path_buf();
        let engine = self.index()?.engine().map(|e| e.root().to_path_buf());
        Some((project, engine))
    }

    /// The symbol index, while the module is on and a project is open.
    pub fn index(&self) -> Option<Arc<Index>> {
        self.navigation.st().index.clone()
    }

    pub fn index_status(&self) -> Option<IndexStatus> {
        self.index().map(|i| i.status())
    }

    /// Where the identifier `name` (with the scope written before it) used in
    /// the file `file` may be defined. `None` when the index is off.
    pub fn index_definitions(
        &self,
        file: &Path,
        name: &str,
        qualifier: &str,
    ) -> Option<Definitions> {
        let index = self.index()?;
        // A file outside the project (opened from elsewhere) has no context.
        let rel = self
            .project_files()
            .and_then(|f| f.relative(file))
            .unwrap_or_default();
        Some(index.definitions(&DefinitionQuery {
            file: &rel,
            name,
            qualifier,
        }))
    }

    /// Where the local variable or parameter `name` used at (`line` from 1,
    /// `column` in characters) of `file` is declared. `None`: it is not a
    /// local, the file cannot be read, or the index is off.
    pub fn index_local_declaration(
        &self,
        file: &Path,
        name: &str,
        line: u32,
        column: u32,
    ) -> Option<fennec_index::LocalDeclaration> {
        let index = self.index()?;
        let source = std::fs::read_to_string(file).ok()?;
        let csharp = fennec_index::is_csharp_file(file);
        fennec_index::local_declaration(&source, csharp, name, line, column, &index.extra_macros())
    }

    /// The file `#include "include"` means in `file`: a project file, or an
    /// engine header when those are on. Absolute path.
    pub fn index_resolve_include(&self, file: &Path, include: &str) -> Option<PathBuf> {
        let rel = self.project_files()?.relative(file).unwrap_or_default();
        let (project, engine) = self.index_roots()?;
        let (found, in_engine) = self.index()?.resolve_include_or_engine(&rel, include)?;
        let root = if in_engine { engine? } else { project };
        Some(root.join(found))
    }

    /// The source of a header or the header of a source file (relative
    /// paths, best first). Uses the index; without it, the file list.
    pub fn index_counterparts(&self, file: &Path) -> Vec<String> {
        let Some(files) = self.project_files() else {
            return Vec::new();
        };
        let Some(rel) = files.relative(file) else {
            return Vec::new();
        };
        if let Some(index) = self.index() {
            return index.counterparts(&rel);
        }
        let names = fennec_index::counterpart_names(&rel);
        if names.is_empty() {
            return Vec::new();
        }
        let mut named = Vec::new();
        files.with_fuzzy_list(|list| {
            list.for_each(|p| {
                let name = p.rsplit('/').next().unwrap_or(p).to_lowercase();
                if names.contains(&name) {
                    named.push(p.to_string());
                }
            });
        });
        fennec_index::counterparts_among(&rel, named.iter().map(String::as_str))
    }

    /// The `#include` lines that mean `file`. `None` when the index is off.
    pub fn index_who_includes(&self, file: &Path) -> Option<Vec<fennec_index::IncludeRef>> {
        let index = self.index()?;
        let rel = self.project_files()?.relative(file)?;
        Some(index.who_includes(&rel))
    }

    /// The symbols of `file` in file order. `None` when the index is off.
    pub fn index_outline(&self, file: &Path) -> Option<Vec<OutlineEntry>> {
        let index = self.index()?;
        if let Some(rel) = self.project_files()?.relative(file) {
            return Some(index.outline(&rel));
        }
        // An engine header opened from go to definition.
        let engine = index.engine()?;
        let rel = file
            .strip_prefix(engine.root())
            .ok()?
            .to_string_lossy()
            .replace('\\', "/");
        Some(engine.outline(&rel))
    }

    // -------------------------------------------------------- symbol picker

    /// Opens the Ctrl+T matching state: a snapshot of the symbols of the
    /// project (blocking: call it off the main thread). Returns how many.
    pub fn symbols_open(&self) -> Result<usize, String> {
        let (index, generation) = {
            let mut s = self.navigation.st();
            s.symbol_picker = None;
            s.symbol_generation += 1;
            (
                s.index.clone().ok_or("the code index is off")?,
                s.symbol_generation,
            )
        };
        let picker = index.symbol_picker();
        let len = picker.len();
        let mut s = self.navigation.st();
        // Closed (or reopened) meanwhile: drop it.
        if s.symbol_generation == generation {
            s.symbol_picker = Some(Arc::new(Mutex::new(picker)));
        }
        Ok(len)
    }

    /// Best symbols for `query`. Empty when the picker is not open.
    pub fn symbols_query(&self, query: &str) -> Vec<SymbolMatch> {
        let (index, picker) = {
            let s = self.navigation.st();
            (s.index.clone(), s.symbol_picker.clone())
        };
        let (Some(index), Some(picker)) = (index, picker) else {
            return Vec::new();
        };
        let mut p = picker.lock().expect("symbol picker");
        index.search_symbols(&mut p, query, MAX_SYMBOL_RESULTS)
    }

    /// Frees the Ctrl+T matching state.
    pub fn symbols_close(&self) {
        let mut s = self.navigation.st();
        s.symbol_picker = None;
        s.symbol_generation += 1;
    }

    // ----------------------------------------------------------- quick open

    /// Opens the Ctrl+P matching state: walks the project on first use
    /// (blocking: call it off the main thread), then snapshots the fuzzy
    /// list into `nucleo` items. Returns the number of files searched.
    pub fn fuzzy_open(&self) -> Result<usize, String> {
        let (files, recent, generation) = {
            let mut s = self.navigation.st();
            s.fuzzy = None;
            s.fuzzy_generation += 1;
            let files = s.files.clone().ok_or("no project")?;
            (files, s.recent_files.clone(), s.fuzzy_generation)
        };
        self.watch_files();
        let picker = files.with_fuzzy_list(|list| FuzzyPicker::new(list, &recent));
        let len = picker.len();
        let mut s = self.navigation.st();
        // Closed (or reopened) while the list was being walked: drop it.
        if s.fuzzy_generation == generation {
            s.fuzzy = Some(Arc::new(Mutex::new(picker)));
        }
        Ok(len)
    }

    /// Best matches for `query` (empty: recent files). Empty when the
    /// picker is not open.
    pub fn fuzzy_query(&self, query: &str) -> Vec<FuzzyMatch> {
        let Some(picker) = self.navigation.st().fuzzy.clone() else {
            return Vec::new();
        };
        let mut p = picker.lock().expect("fuzzy picker");
        p.search(query, MAX_RESULTS)
    }

    /// Frees the matching state of the picker.
    pub fn fuzzy_close(&self) {
        let mut s = self.navigation.st();
        s.fuzzy = None;
        s.fuzzy_generation += 1;
    }

    /// Records a file opened in the viewer as recently opened (ranked first
    /// by Ctrl+P). Files outside the project are ignored.
    pub fn record_recent_file(&self, path: &Path) {
        let Some(rel) = self.project_files().and_then(|f| f.relative(path)) else {
            return;
        };
        let recent = {
            let mut s = self.navigation.st();
            if !touch_recent(&mut s.recent_files, &rel, MAX_RECENT_FILES) {
                return;
            }
            s.recent_files.clone()
        };
        self.update_project_state(|st| st.recent_files = recent);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use fennec_files::Change;

    #[test]
    fn watch_events_are_sent_relative_to_the_root() {
        let root = Path::new(r"C:\P");
        let e = WatchEvent::Changes(vec![
            Change {
                path: PathBuf::from(r"C:\P\Source\A.h"),
                kind: ChangeKind::Created,
            },
            Change {
                path: PathBuf::from(r"C:\P"),
                kind: ChangeKind::Modified,
            },
            Change {
                path: PathBuf::from(r"C:\Other\B.h"),
                kind: ChangeKind::Removed,
            },
        ]);
        let UiEvent::FilesChanged { changes, rescan } = files_event(root, &e) else {
            panic!()
        };
        assert!(!rescan);
        assert_eq!(
            changes,
            vec![FileChange {
                path: "Source/A.h".into(),
                kind: "created"
            }]
        );
        let UiEvent::FilesChanged { changes, rescan } = files_event(root, &WatchEvent::Rescan)
        else {
            panic!()
        };
        assert!(rescan && changes.is_empty());
    }
}

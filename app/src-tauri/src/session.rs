//! One window = one project: build / run / stop, editor log, problems.

use crate::core::AppCore;
use crate::events::{EventBus, FileChange, Line, Pane, UiEvent};
use fennec_core::{Action, CommandSpec, Project, ProjectInfo, RunMode, Selection, split_args};
use fennec_diagnostics::{
    BuildEvent, BuildLineParser, Diagnostic, DiagnosticFormat, LogVerbosity, ProblemSource,
    ProblemStore, Severity, UnrealLogParser, is_live_coding_block,
};
use fennec_files::{
    ChangeKind, FolderEntry, FuzzyMatch, FuzzyPicker, MAX_RECENT_FILES, MAX_RESULTS, ProjectFiles,
    WatchEvent, touch_recent,
};
use fennec_index::{
    DefinitionQuery, Definitions, Index, IndexStatus, MAX_SYMBOL_RESULTS, OutlineEntry,
    SymbolMatch, SymbolPicker,
};
use fennec_runner::{ProcessEvent, ProcessHandle, Stream};
use fennec_settings::{Layout, ProjectState};
use fennec_unreal::editor_process::editor_running;
use fennec_unreal::log_tail::{TailEvent, spawn_tail};
use fennec_unreal::{UnrealProject, settings as ue};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// Engine header indexes in use, by database. Windows on projects of the
/// same engine build share one, so it is built once.
static ENGINE_INDEXES: Mutex<Option<HashMap<PathBuf, Weak<Index>>>> = Mutex::new(None);

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// What `build` / `play` did, so the UI can follow up.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Started,
    /// Live Coding was triggered in the running editor instead of a build.
    LiveCoding,
    /// The user must choose between Live Coding and cancelling.
    AskLiveCoding,
    /// Nothing started; a notice explains why.
    Blocked,
    /// The editor is already running: it was brought to the front.
    FocusedEditor,
}

#[derive(Default)]
struct State {
    project: Option<Arc<dyn Project>>,
    plain_root: Option<PathBuf>,
    selection: Option<Selection>,
    run_mode: Option<RunMode>,
    /// Extra arguments for Play / Run, as typed.
    launch_args: String,
    build: Option<ProcessHandle>,
    run: Option<ProcessHandle>,
    run_tail: Option<Arc<AtomicBool>>,
    editor_tail: Option<Arc<AtomicBool>>,
    monitor: Option<Arc<AtomicBool>>,
    /// Launch after the current build succeeds.
    pending_play: Option<RunMode>,
    /// Sources that already raised their first-error toast this session.
    alerted: HashSet<ProblemSource>,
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
    /// Semantic search vectors, while the index and the `ai` module with
    /// its semantic search option are on.
    semantic: Option<Arc<fennec_ai::EmbeddingPipeline>>,
    /// A build / a Play or Run started by Fennec is running: embedding
    /// waits (it would compete for the GPU and the CPU).
    building: bool,
    playing: bool,
    /// Ctrl+T matching state while the symbol picker is shown.
    symbol_picker: Option<Arc<Mutex<SymbolPicker>>>,
    /// Like `fuzzy_generation`, for the symbol picker.
    symbol_generation: u64,
}

/// Editor monitor period: 2 s while an editor of the project runs, 4 s otherwise.
fn monitor_interval(editor_running: bool) -> Duration {
    Duration::from_secs(if editor_running { 2 } else { 4 })
}

pub struct Session {
    pub label: String,
    pub bus: EventBus,
    core: Arc<AppCore>,
    state: Mutex<State>,
    problems: Mutex<ProblemStore>,
    /// Whether an editor of the project runs, kept by the editor monitor; the
    /// log tails poll faster while it is set.
    editor_running: Arc<AtomicBool>,
    /// Text search (see `search::start`).
    pub searches: crate::search::Searches,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedProject {
    pub info: ProjectInfo,
    pub selection: Selection,
    pub run_mode: Option<RunMode>,
    pub launch_args: String,
    pub muted_categories: Vec<String>,
    pub remote_enabled_in_project: bool,
    pub layout: Layout,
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

fn level_of(v: LogVerbosity) -> char {
    match v {
        LogVerbosity::VeryVerbose | LogVerbosity::Verbose => 'v',
        LogVerbosity::Log => 'l',
        LogVerbosity::Display => 'd',
        LogVerbosity::Warning => 'w',
        LogVerbosity::Error => 'e',
        LogVerbosity::Fatal => 'f',
    }
}

fn level_of_severity(s: Severity) -> char {
    match s {
        Severity::Info => 'l',
        Severity::Warning => 'w',
        Severity::Error => 'e',
        Severity::Crash => 'f',
    }
}

impl Session {
    pub fn new(label: String, core: Arc<AppCore>) -> Arc<Self> {
        Arc::new(Self {
            label,
            bus: EventBus::new(),
            core,
            state: Mutex::default(),
            problems: Mutex::default(),
            editor_running: Arc::default(),
            searches: Default::default(),
        })
    }

    fn st(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("session state")
    }

    pub fn project(&self) -> Option<Arc<dyn Project>> {
        self.st().project.clone()
    }

    pub fn project_root(&self) -> Option<PathBuf> {
        let s = self.st();
        s.project
            .as_ref()
            .map(|p| p.info().root.clone())
            .or_else(|| s.plain_root.clone())
    }

    fn unreal(&self) -> Option<Arc<dyn Project>> {
        self.project().filter(|p| p.as_any().is::<UnrealProject>())
    }

    // ---------------------------------------------------------------- open

    pub fn open(self: &Arc<Self>, project: Box<dyn Project>) -> OpenedProject {
        self.shutdown();
        let project: Arc<dyn Project> = Arc::from(project);
        let info = project.info().clone();
        let saved = self.core.store.project_state(&info.root);
        let selection = saved
            .selection
            .clone()
            .filter(|s| {
                info.configurations.contains(&s.configuration)
                    && info.targets.iter().any(|t| t.name == s.target)
            })
            .unwrap_or_else(|| info.default_selection.clone());
        let run_mode = saved
            .run_mode
            .filter(|m| info.run_modes.contains(m))
            .or(info.run_modes.first().copied());
        {
            let mut s = self.st();
            s.project = Some(project.clone());
            s.plain_root = None;
            s.selection = Some(selection.clone());
            s.run_mode = run_mode;
            s.launch_args = saved.launch_args.clone();
            s.files = Some(self.new_project_files(&info.root));
            s.recent_files = saved.recent_files.clone();
        }
        self.sync_index();
        *self.problems.lock().expect("problems") = ProblemStore::new();

        let mut remote_enabled = false;
        if let Some(ue_project) = project.as_any().downcast_ref::<UnrealProject>() {
            remote_enabled = fennec_unreal::config::remote_execution_enabled(&info.file);
            let follow = self
                .core
                .module_value(fennec_unreal::MODULE_ID, ue::FOLLOW_EXTERNAL_SESSIONS)
                == Value::Bool(true);
            if follow {
                self.start_editor_tail(ue_project);
            }
            self.start_monitor(ue_project, info.root.clone());
        }
        let mut layout = saved.layout;
        layout.drop_missing(&info.root);
        OpenedProject {
            info,
            selection,
            run_mode,
            launch_args: saved.launch_args,
            muted_categories: saved.muted_categories,
            remote_enabled_in_project: remote_enabled,
            layout,
        }
    }

    /// Plain folder mode: no build actions, but files, tree and layout.
    /// Returns the layout saved for the folder.
    pub fn open_plain(&self, root: PathBuf) -> Layout {
        self.shutdown();
        let saved = self.core.store.project_state(&root);
        let mut layout = saved.layout;
        layout.drop_missing(&root);
        let mut s = self.st();
        s.project = None;
        s.files = Some(self.new_project_files(&root));
        s.recent_files = saved.recent_files;
        s.plain_root = Some(root);
        drop(s);
        self.sync_index();
        layout
    }

    /// Stops background work tied to the project. A running editor or game
    /// is left alone; builds are stopped.
    pub fn core(&self) -> &Arc<AppCore> {
        &self.core
    }

    pub fn shutdown(&self) {
        self.searches.cancel();
        // The context files handed to an external agent for this project.
        if let Some(root) = self.project_root() {
            crate::handoff::remove_project_files(&crate::handoff::context_dir(), &root);
        }
        let mut s = self.st();
        for flag in [s.editor_tail.take(), s.run_tail.take(), s.monitor.take()]
            .into_iter()
            .flatten()
        {
            flag.store(false, Ordering::Relaxed);
        }
        if let Some(b) = s.build.take() {
            b.kill();
        }
        s.run = None;
        s.pending_play = None;
        s.alerted.clear();
        // Before the files: the index and the vectors follow their watcher.
        let had_semantic = s.semantic.take().is_some();
        let had_index = s.index.take().is_some();
        s.building = false;
        s.playing = false;
        if let Some(files) = s.files.take() {
            files.close();
        }
        if had_index {
            self.bus.send(UiEvent::IndexStatus { status: None });
        }
        if had_semantic {
            self.bus.send(UiEvent::SemanticStatus { status: None });
        }
        s.files_forwarded = false;
        s.recent_files.clear();
        s.fuzzy = None;
        s.fuzzy_generation += 1;
        s.symbol_picker = None;
        s.symbol_generation += 1;
    }

    // --------------------------------------------------------------- files

    fn new_project_files(&self, root: &Path) -> Arc<ProjectFiles> {
        let f = self.core.settings.lock().expect("settings").files.clone();
        Arc::new(ProjectFiles::new(root, &f.exclude, &f.fuzzy_exclude))
    }

    /// Files of the open project, for the tree, fuzzy search and text
    /// search. `None` when no project or folder is open.
    pub fn project_files(&self) -> Option<Arc<ProjectFiles>> {
        self.st().files.clone()
    }

    /// Starts the project watcher (if not running) and forwards its events
    /// to the window as [`UiEvent::FilesChanged`]. Idempotent: every feature
    /// that shows files calls it on first use. A watcher that cannot start
    /// is logged once; features keep working without live updates.
    pub fn watch_files(&self) {
        let files = {
            let mut s = self.st();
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
    /// module (on or off) and its settings. Called when a project opens and
    /// when the module changes.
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
            let s = self.st();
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
                        self.st().index = Some(index.clone());
                        self.sync_engine(&index, engine_wanted);
                    }
                    Err(e) => {
                        log::warn!("{}: symbol index unavailable: {e}", files.root().display())
                    }
                }
            }
            (false, Some(_)) => {
                self.st().index = None;
                self.bus.send(UiEvent::IndexStatus { status: None });
            }
            (false, None) => {}
        }
        self.sync_semantic();
    }

    // ------------------------------------------------------ semantic search

    /// Starts or stops the semantic search pipeline to match the `ai`
    /// module, its semantic search option and the index. Started, it only
    /// updates a store prepared before; the first pass waits for "Prepare".
    pub fn sync_semantic(&self) {
        let wanted = self
            .core
            .ai_wanted()
            .features
            .contains(&fennec_ai::Feature::SemanticSearch);
        let (files, index, current) = {
            let s = self.st();
            (s.files.clone(), s.index.clone(), s.semantic.is_some())
        };
        match (wanted, files, index, current) {
            (true, Some(files), Some(index), false) => {
                let store = fennec_ai::vectors::vectors_path(self.core.ai.dir(), files.root());
                let bus = self.bus.clone();
                let core = Arc::downgrade(&self.core);
                let started = fennec_ai::EmbeddingPipeline::for_project(
                    files.clone(),
                    index,
                    Arc::new(self.core.ai_embeddings.clone()),
                    &store,
                    move |status| {
                        bus.send(UiEvent::SemanticStatus {
                            status: Some(status.clone()),
                        });
                    },
                    // The model was deleted or never downloaded: download it
                    // (the status bar shows the progress); the pass resumes.
                    move || {
                        if let Some(core) = core.upgrade() {
                            core.sync_ai(true);
                        }
                    },
                );
                match started {
                    Ok(pipeline) => {
                        let status = pipeline.status();
                        let mut s = self.st();
                        pipeline.set_paused(s.building || s.playing);
                        s.semantic = Some(Arc::new(pipeline));
                        drop(s);
                        self.bus.send(UiEvent::SemanticStatus {
                            status: Some(status),
                        });
                    }
                    Err(e) => log::warn!(
                        "{}: semantic search unavailable: {e}",
                        files.root().display()
                    ),
                }
            }
            (true, Some(_), Some(_), true) => {}
            (_, _, _, true) => {
                self.st().semantic = None;
                self.bus.send(UiEvent::SemanticStatus { status: None });
            }
            _ => {}
        }
    }

    /// The semantic search pipeline, while it is on.
    pub fn semantic(&self) -> Option<Arc<fennec_ai::EmbeddingPipeline>> {
        self.st().semantic.clone()
    }

    fn set_busy(&self, building: Option<bool>, playing: Option<bool>) {
        if building == Some(true) || playing == Some(true) {
            // The editor needs the GPU: idle models go.
            self.core.unload_ai_for_gpu();
        }
        let mut s = self.st();
        if let Some(b) = building {
            s.building = b;
        }
        if let Some(p) = playing {
            s.playing = p;
        }
        if let Some(semantic) = &s.semantic {
            semantic.set_paused(s.building || s.playing);
        }
    }

    /// The folder that contains `Engine/` for an Unreal project.
    fn engine_root(&self) -> Option<PathBuf> {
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

    /// Where relative paths of the index resolve: the project, and the
    /// engine when its headers are attached.
    pub fn index_roots(&self) -> Option<(PathBuf, Option<PathBuf>)> {
        let project = self.project_files()?.root().to_path_buf();
        let engine = self.index()?.engine().map(|e| e.root().to_path_buf());
        Some((project, engine))
    }

    /// The symbol index, while the module is on and a project is open.
    pub fn index(&self) -> Option<Arc<Index>> {
        self.st().index.clone()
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

    /// Opens the Ctrl+T matching state: a snapshot of the symbols of the
    /// project (blocking: call it off the main thread). Returns how many.
    pub fn symbols_open(&self) -> Result<usize, String> {
        let (index, generation) = {
            let mut s = self.st();
            s.symbol_picker = None;
            s.symbol_generation += 1;
            (
                s.index.clone().ok_or("the code index is off")?,
                s.symbol_generation,
            )
        };
        let picker = index.symbol_picker();
        let len = picker.len();
        let mut s = self.st();
        // Closed (or reopened) meanwhile: drop it.
        if s.symbol_generation == generation {
            s.symbol_picker = Some(Arc::new(Mutex::new(picker)));
        }
        Ok(len)
    }

    /// Best symbols for `query`. Empty when the picker is not open.
    pub fn symbols_query(&self, query: &str) -> Vec<SymbolMatch> {
        let (index, picker) = {
            let s = self.st();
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
        let mut s = self.st();
        s.symbol_picker = None;
        s.symbol_generation += 1;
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

    /// Pauses parsing while a build runs, so it does not compete with it.
    fn pause_index(&self, paused: bool) {
        if let Some(index) = self.index() {
            index.set_paused(paused);
        }
        self.set_busy(Some(paused), None);
    }

    // ----------------------------------------------------------- quick open

    /// Opens the Ctrl+P matching state: walks the project on first use
    /// (blocking: call it off the main thread), then snapshots the fuzzy
    /// list into `nucleo` items. Returns the number of files searched.
    pub fn fuzzy_open(&self) -> Result<usize, String> {
        let (files, recent, generation) = {
            let mut s = self.st();
            s.fuzzy = None;
            s.fuzzy_generation += 1;
            let files = s.files.clone().ok_or("no project")?;
            (files, s.recent_files.clone(), s.fuzzy_generation)
        };
        self.watch_files();
        let picker = files.with_fuzzy_list(|list| FuzzyPicker::new(list, &recent));
        let len = picker.len();
        let mut s = self.st();
        // Closed (or reopened) while the list was being walked: drop it.
        if s.fuzzy_generation == generation {
            s.fuzzy = Some(Arc::new(Mutex::new(picker)));
        }
        Ok(len)
    }

    /// Best matches for `query` (empty: recent files). Empty when the
    /// picker is not open.
    pub fn fuzzy_query(&self, query: &str) -> Vec<FuzzyMatch> {
        let Some(picker) = self.st().fuzzy.clone() else {
            return Vec::new();
        };
        let mut p = picker.lock().expect("fuzzy picker");
        p.search(query, MAX_RESULTS)
    }

    /// Frees the matching state of the picker.
    pub fn fuzzy_close(&self) {
        let mut s = self.st();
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
            let mut s = self.st();
            if !touch_recent(&mut s.recent_files, &rel, MAX_RECENT_FILES) {
                return;
            }
            s.recent_files.clone()
        };
        self.update_project_state(|st| st.recent_files = recent);
    }

    fn update_project_state(&self, f: impl FnOnce(&mut ProjectState)) {
        let Some(root) = self.project_root() else {
            return;
        };
        let mut state = self.core.store.project_state(&root);
        f(&mut state);
        let _ = self.core.store.save_project_state(&root, &state);
    }

    pub fn set_selection(&self, selection: Selection, run_mode: Option<RunMode>) {
        {
            let mut s = self.st();
            s.selection = Some(selection.clone());
            s.run_mode = run_mode;
        }
        self.update_project_state(|st| {
            st.selection = Some(selection);
            st.run_mode = run_mode;
        });
    }

    pub fn set_launch_args(&self, args: String) {
        self.st().launch_args = args.clone();
        self.update_project_state(|st| st.launch_args = args);
    }

    pub fn set_layout(&self, layout: Layout) {
        self.update_project_state(|st| st.layout = layout);
    }

    pub fn set_muted_categories(&self, categories: Vec<String>) {
        self.update_project_state(|st| st.muted_categories = categories);
    }

    // ------------------------------------------------------------ problems

    pub fn problems(&self) -> Vec<fennec_diagnostics::Problem> {
        self.problems.lock().expect("problems").all().to_vec()
    }

    fn clear_problems(&self, source: ProblemSource) {
        self.problems.lock().expect("problems").clear_source(source);
        self.st().alerted.remove(&source);
        self.bus.send(UiEvent::ProblemsCleared { source });
    }

    pub fn clear_problems_cmd(&self, source: ProblemSource) {
        self.clear_problems(source);
    }

    /// Records a problem and raises alerts for new ones. Returns its id.
    fn add_problem(&self, source: ProblemSource, d: Diagnostic, cwd: Option<&Path>) -> u64 {
        self.record_problem(source, d, cwd, true)
    }

    /// Like [`Self::add_problem`]; `alert = false` records silently (history
    /// replayed when the project opens must not raise toasts or notifications).
    fn record_problem(
        &self,
        source: ProblemSource,
        mut d: Diagnostic,
        cwd: Option<&Path>,
        alert: bool,
    ) -> u64 {
        if let (Some(loc), Some(cwd)) = (d.location.as_mut(), cwd)
            && loc.file.is_relative()
        {
            loc.file = cwd.join(&loc.file);
        }
        let severity = d.severity;
        let message = d.message.clone();
        let (out, problem) = {
            let mut store = self.problems.lock().expect("problems");
            let out = store.add(source, d, now_ms());
            (out, store.get(out.id).cloned())
        };
        if let Some(problem) = problem {
            self.bus.send(UiEvent::Problem { problem });
        }
        if !alert {
            return out.id;
        }
        if out.is_new && severity >= Severity::Warning {
            let first = severity >= Severity::Error && self.st().alerted.insert(source);
            self.bus.send(UiEvent::Alert {
                severity,
                problem_id: Some(out.id),
                message,
                first_in_session: first,
            });
        }
        out.id
    }

    fn add_detail(&self, id: u64, detail: String) {
        let problem = {
            let mut store = self.problems.lock().expect("problems");
            store.add_detail(id, detail);
            store.get(id).cloned()
        };
        if let Some(problem) = problem {
            self.bus.send(UiEvent::Problem { problem });
        }
    }

    // --------------------------------------------------------------- build

    fn selection(&self) -> Option<Selection> {
        self.st().selection.clone()
    }

    fn editor_running(&self) -> bool {
        self.unreal()
            .and_then(|p| {
                p.as_any()
                    .downcast_ref::<UnrealProject>()
                    .and_then(UnrealProject::editor_running)
            })
            .unwrap_or(false)
    }

    /// Build, Rebuild or Clean. `strategy` answers a previous `AskLiveCoding`.
    pub fn build(
        self: &Arc<Self>,
        action: Action,
        strategy: Option<&str>,
    ) -> Result<Outcome, String> {
        let project = self.project().ok_or("no project")?;
        if self
            .st()
            .build
            .as_ref()
            .is_some_and(ProcessHandle::is_running)
        {
            return Err("a build is already running".into());
        }
        if self.unreal().is_some() && self.editor_running() {
            if action == Action::Clean {
                self.bus
                    .notice("notice.editorRunningClean", None, Some("focusEditor"));
                return Ok(Outcome::Blocked);
            }
            let setting = self
                .core
                .module_value(fennec_unreal::MODULE_ID, ue::BUILD_WHILE_EDITOR_OPEN);
            let choice = strategy.unwrap_or(setting.as_str().unwrap_or("live_coding"));
            return Ok(match choice {
                "live_coding" => self.live_coding(),
                "ask" => Outcome::AskLiveCoding,
                "cancel" => Outcome::Blocked,
                _ => {
                    self.bus
                        .notice("notice.liveCodingActive", None, Some("focusEditor"));
                    Outcome::Blocked
                }
            });
        }
        let selection = self.selection().ok_or("no selection")?;
        let spec = project
            .command(action, &selection)
            .map_err(|e| e.to_string())?;
        let label = match action {
            Action::Build => "build",
            Action::Rebuild => "rebuild",
            Action::Clean => "clean",
            Action::Run { .. } => "run",
        };
        self.spawn_build(spec, label)?;
        Ok(Outcome::Started)
    }

    /// Runs a command in the Build pane, parsing compiler output.
    pub fn spawn_build(self: &Arc<Self>, spec: CommandSpec, label: &str) -> Result<(), String> {
        self.clear_problems(ProblemSource::Build);
        self.bus.send(UiEvent::ClearPane { pane: Pane::Build });
        self.bus.lines(
            Pane::Build,
            vec![Line::new(format!("> {}", spec.display()), 'c')],
        );

        let parser = Mutex::new(BuildLineParser::new());
        let last_problem: Mutex<Option<u64>> = Mutex::new(None);
        let me = self.clone();
        let cwd = spec.cwd.clone();
        let parse = spec.format == DiagnosticFormat::Compiler;
        let label_owned = label.to_string();
        let started = std::time::Instant::now();
        let handle = fennec_runner::spawn(&spec, move |e| match e {
            ProcessEvent::Line { text, stream } => {
                let mut line = Line::new(text, if stream == Stream::Stderr { 'w' } else { 'l' });
                if is_live_coding_block(&line.t) {
                    me.bus
                        .notice("notice.liveCodingActive", None, Some("liveCoding"));
                }
                if parse {
                    match parser.lock().expect("parser").feed(&line.t) {
                        Some(BuildEvent::New(d)) => {
                            line.l = level_of_severity(d.severity);
                            let id = me.add_problem(ProblemSource::Build, d, Some(&cwd));
                            line.p = Some(id);
                            *last_problem.lock().expect("last") = Some(id);
                        }
                        Some(BuildEvent::Detail(s)) => {
                            if let Some(id) = *last_problem.lock().expect("last") {
                                me.add_detail(id, s);
                                line.p = Some(id);
                            }
                        }
                        None => {}
                    }
                }
                me.bus.lines(Pane::Build, vec![line]);
            }
            ProcessEvent::Exited { code, killed } => {
                let secs = started.elapsed().as_secs_f32();
                let ok = code == Some(0) && !killed;
                me.bus.lines(
                    Pane::Build,
                    vec![Line::new(
                        format!(
                            "{} ({secs:.1}s, exit code {})",
                            if ok {
                                "Done"
                            } else if killed {
                                "Stopped"
                            } else {
                                "Failed"
                            },
                            code.map_or("-".into(), |c| c.to_string())
                        ),
                        if ok { 'i' } else { 'e' },
                    )],
                );
                // Start a pending Play first: the UI then never sees a moment
                // where nothing runs, so Play cannot be clicked again.
                me.pause_index(false);
                me.after_build(ok);
                me.bus.send(UiEvent::Process {
                    pane: Pane::Build,
                    running: false,
                    code,
                    killed,
                    label: label_owned.clone(),
                });
            }
        })
        .map_err(|e| format!("cannot start {}: {e}", spec.program.display()))?;
        self.st().build = Some(handle);
        self.pause_index(true);
        self.bus.send(UiEvent::Process {
            pane: Pane::Build,
            running: true,
            code: None,
            killed: false,
            label: label.into(),
        });
        Ok(())
    }

    fn after_build(self: &Arc<Self>, ok: bool) {
        let pending = self.st().pending_play.take();
        if let Some(mode) = pending {
            if ok {
                if let Err(e) = self.run(mode) {
                    self.bus.notice("notice.runFailed", Some(e), None);
                }
            } else {
                self.bus.notice("notice.playCancelled", None, None);
            }
        }
    }

    // ---------------------------------------------------------------- play

    /// Play (F5): build then launch; `build_first = false` for Ctrl+F5.
    pub fn play(self: &Arc<Self>, build_first: bool) -> Result<Outcome, String> {
        let project = self.project().ok_or("no project")?;
        let mode = self.st().run_mode.ok_or("this project cannot be run")?;
        if self.st().pending_play.is_some() {
            // Already building before a launch: a second Play changes nothing.
            return Ok(Outcome::Started);
        }
        if self
            .st()
            .run
            .as_ref()
            .is_some_and(ProcessHandle::is_running)
        {
            if self.unreal().is_some() && self.focus_editor() {
                return Ok(Outcome::FocusedEditor);
            }
            return Err("already running".into());
        }
        if self.unreal().is_some() && self.editor_running() && mode == RunMode::Editor {
            // The editor is open (maybe started elsewhere): compile with Live
            // Coding if asked to build, then bring it to the front.
            if build_first {
                let _ = self.live_coding();
            }
            self.focus_editor();
            return Ok(Outcome::FocusedEditor);
        }
        if !build_first {
            self.run(mode)?;
            return Ok(Outcome::Started);
        }
        let mut selection = self.selection().ok_or("no selection")?;
        if let Some(ue_project) = project.as_any().downcast_ref::<UnrealProject>() {
            // Play runs UnrealEditor(.exe -game): it needs the editor target.
            selection.target = ue_project.editor_target().to_string();
        }
        let spec = project
            .command(Action::Build, &selection)
            .map_err(|e| e.to_string())?;
        self.st().pending_play = Some(mode);
        if let Err(e) = self.spawn_build(spec, "build") {
            self.st().pending_play = None;
            return Err(e);
        }
        Ok(Outcome::Started)
    }

    fn run(self: &Arc<Self>, mode: RunMode) -> Result<(), String> {
        let project = self.project().ok_or("no project")?;
        let selection = self.selection().ok_or("no selection")?;
        let spec = project
            .command(Action::Run { mode }, &selection)
            .map_err(|e| e.to_string())?;
        let spec = project.with_launch_args(spec, &split_args(&self.st().launch_args));
        self.clear_problems(ProblemSource::Run);
        self.bus.send(UiEvent::ClearPane { pane: Pane::Run });
        self.bus.lines(
            Pane::Run,
            vec![Line::new(format!("> {}", spec.display()), 'c')],
        );

        let unreal = self.unreal();
        let ue_project = unreal
            .as_ref()
            .and_then(|p| p.as_any().downcast_ref::<UnrealProject>());
        let is_editor_log =
            ue_project.is_some_and(|p| spec.log_file.as_ref() == Some(&p.log_file()));
        if let Some(log) = spec.log_file.clone() {
            if let (true, Some(ue_project)) = (is_editor_log, ue_project) {
                // Followed by the editor tail; make sure it runs.
                if self.st().editor_tail.is_none() {
                    self.start_editor_tail(ue_project);
                }
            } else {
                // Our own -abslog file: start fresh.
                let _ = std::fs::remove_file(&log);
                let flag = self.start_log_tail(log, Pane::Run, ProblemSource::Run, true, false);
                if let Some(old) = self.st().run_tail.replace(flag) {
                    old.store(false, Ordering::Relaxed);
                }
            }
        }

        let me = self.clone();
        let cwd = spec.cwd.clone();
        let is_unreal = self.unreal().is_some();
        // .NET unhandled exception: the message line, then "   at ..." frames.
        let crash: Mutex<Option<u64>> = Mutex::new(None);
        let handle = fennec_runner::spawn(&spec, move |e| match e {
            ProcessEvent::Line { text, stream } => {
                let mut line = Line::new(text, if stream == Stream::Stderr { 'w' } else { 'l' });
                let mut crash = crash.lock().expect("crash");
                if line.t.starts_with("Unhandled exception.")
                    || line.t.starts_with("Unhandled Exception:")
                {
                    let d = Diagnostic::new(Severity::Crash, line.t.clone());
                    line.l = 'f';
                    let id = me.add_problem(ProblemSource::Run, d, Some(&cwd));
                    line.p = Some(id);
                    *crash = Some(id);
                } else if let Some(id) = *crash {
                    let frame = line.t.trim_start();
                    if frame.starts_with("at ") || frame.starts_with("---") {
                        me.add_detail(id, frame.to_string());
                        line.p = Some(id);
                        line.l = 'f';
                    }
                }
                me.bus.lines(Pane::Run, vec![line]);
            }
            ProcessEvent::Exited { code, killed } => {
                me.bus.info(
                    Pane::Run,
                    format!(
                        "Exited with code {}",
                        code.map_or("-".into(), |c| c.to_string())
                    ),
                );
                me.bus.send(UiEvent::Process {
                    pane: Pane::Run,
                    running: false,
                    code,
                    killed,
                    label: "run".into(),
                });
                // Report a bad exit only when nothing explained it already.
                let explained = crash.lock().expect("crash").is_some();
                if !killed && !explained && code.is_some_and(|c| c != 0) {
                    let (severity, what) = if is_unreal {
                        (Severity::Crash, "The editor exited unexpectedly")
                    } else {
                        (Severity::Error, "The program exited with an error")
                    };
                    let d = Diagnostic::new(
                        severity,
                        format!("{what} (exit code {})", code.unwrap_or_default()),
                    );
                    me.add_problem(ProblemSource::Run, d, None);
                }
                me.set_busy(None, Some(false));
                // Let the tail read the last lines, then stop it.
                let tail = me.st().run_tail.take();
                if let Some(flag) = tail {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(2));
                        flag.store(false, Ordering::Relaxed);
                    });
                }
            }
        })
        .map_err(|e| format!("cannot start {}: {e}", spec.program.display()))?;
        self.st().run = Some(handle);
        self.set_busy(None, Some(true));
        self.bus.send(UiEvent::Process {
            pane: Pane::Run,
            running: true,
            code: None,
            killed: false,
            label: "run".into(),
        });
        Ok(())
    }

    pub fn stop(&self) {
        let mut s = self.st();
        s.pending_play = None;
        for h in [s.build.as_ref(), s.run.as_ref()].into_iter().flatten() {
            h.kill();
        }
    }

    // ---------------------------------------------------------- editor log

    fn start_editor_tail(self: &Arc<Self>, project: &UnrealProject) {
        let log = project.log_file();
        // Replay only if a session is running (or unknown): only the current
        // session is shown.
        let from_start = project.editor_running() != Some(false);
        // A replayed backlog belongs to a session that was already running.
        let flag = self.start_log_tail(
            log,
            Pane::Editor,
            ProblemSource::Editor,
            from_start,
            from_start,
        );
        if let Some(old) = self.st().editor_tail.replace(flag) {
            old.store(false, Ordering::Relaxed);
        }
    }

    fn start_log_tail(
        self: &Arc<Self>,
        log: PathBuf,
        pane: Pane,
        source: ProblemSource,
        from_start: bool,
        silent_backlog: bool,
    ) -> Arc<AtomicBool> {
        let me = Arc::downgrade(self);
        let parser = Mutex::new(UnrealLogParser::new());
        let last_problem: Mutex<Option<u64>> = Mutex::new(None);
        // With `silent_backlog`, the first batch is the history of a session
        // that was already running: shown, but without alerts. Any later
        // session (log recreated) alerts normally.
        let replaying = AtomicBool::new(silent_backlog);
        let root = self.project_root();
        spawn_tail(log, from_start, self.editor_running.clone(), move |event| {
            let Some(me) = me.upgrade() else { return };
            match event {
                TailEvent::SessionStarted { replay } => {
                    *parser.lock().expect("parser") = UnrealLogParser::new();
                    me.clear_problems(source);
                    if !replay {
                        replaying.store(false, Ordering::Relaxed);
                    }
                    if !replay {
                        me.bus.send(UiEvent::ClearPane { pane });
                    }
                }
                TailEvent::Lines(lines) => {
                    let alert = !replaying.swap(false, Ordering::Relaxed);
                    let mut out = Vec::with_capacity(lines.len());
                    let mut p = parser.lock().expect("parser");
                    for raw in lines {
                        let ev = p.feed(&raw);
                        let mut line = Line::new(raw, level_of(ev.entry.verbosity));
                        line.c = ev.entry.category;
                        match ev.problem {
                            Some(BuildEvent::New(d)) => {
                                line.l = level_of_severity(d.severity);
                                let id = me.record_problem(source, d, root.as_deref(), alert);
                                *last_problem.lock().expect("last") = Some(id);
                                line.p = Some(id);
                            }
                            Some(BuildEvent::Detail(s)) => {
                                if let Some(id) = *last_problem.lock().expect("last") {
                                    me.add_detail(id, s);
                                    line.p = Some(id);
                                    line.l = 'f';
                                }
                            }
                            None => {}
                        }
                        out.push(line);
                    }
                    me.bus.lines(pane, out);
                }
            }
        })
    }

    /// Watches whether the project's editor runs and is reachable.
    fn start_monitor(self: &Arc<Self>, project: &UnrealProject, root: PathBuf) {
        let (uproject, log) = (project.info().file.clone(), project.log_file());
        let flag = Arc::new(AtomicBool::new(true));
        self.st().monitor = Some(flag.clone());
        let me = Arc::downgrade(self);
        std::thread::spawn(move || {
            let mut last = None;
            while flag.load(Ordering::Relaxed) {
                let Some(me) = me.upgrade() else { return };
                // Retried here behind the core's back-off if discovery failed.
                let remote = me.core.remote();
                let connected = remote
                    .as_ref()
                    .is_some_and(|r| r.node_for_project(&root).is_some());
                let discovery_error = if remote.is_none() {
                    me.core.discovery_error()
                } else {
                    None
                };
                let running = editor_running(&uproject, &log).unwrap_or(connected);
                me.editor_running.store(running, Ordering::Relaxed);
                let ours = me.st().run.as_ref().is_some_and(ProcessHandle::is_running);
                let now = (running, running && !ours, connected, discovery_error);
                if last.as_ref() != Some(&now) {
                    me.bus.send(UiEvent::EditorSession {
                        running: now.0,
                        external: now.1,
                        connected: now.2,
                        discovery_error: now.3.clone(),
                    });
                    last = Some(now);
                }
                drop(me);
                std::thread::sleep(monitor_interval(running));
            }
        });
    }

    // --------------------------------------------------------- unreal tools

    fn ue_root(&self) -> Result<PathBuf, String> {
        self.unreal()
            .map(|p| p.info().root.clone())
            .ok_or_else(|| "not an Unreal project".into())
    }

    pub fn live_coding(&self) -> Outcome {
        let Ok(root) = self.ue_root() else {
            return Outcome::Blocked;
        };
        let result = self
            .core
            .remote()
            .ok_or_else(|| "discovery unavailable".to_string())
            .and_then(|r| r.live_coding_compile(&root).map_err(|e| e.to_string()));
        match result {
            Ok(()) => {
                self.bus.info(Pane::Editor, "Live Coding compile requested");
                Outcome::LiveCoding
            }
            Err(e) => {
                self.bus
                    .notice("notice.editorUnreachable", Some(e), Some("focusEditor"));
                Outcome::Blocked
            }
        }
    }

    pub fn open_asset(&self, asset: &str) -> Result<(), String> {
        let root = self.ue_root()?;
        let remote = self.core.remote().ok_or("discovery unavailable")?;
        remote.open_asset(&root, asset).map_err(|e| e.to_string())
    }

    /// Brings the editor window to the front.
    pub fn focus_editor(&self) -> bool {
        let own = self
            .st()
            .run
            .as_ref()
            .filter(|h| h.is_running())
            .map(ProcessHandle::pid);
        let pid = own.or_else(|| {
            let root = self.ue_root().ok()?;
            self.core.remote()?.editor_pid(&root).ok()
        });
        pid.is_some_and(fennec_unreal::focus_process_window)
    }

    pub fn regenerate_project_files(self: &Arc<Self>) -> Result<(), String> {
        let project = self.unreal().ok_or("not an Unreal project")?;
        let ue_project = project
            .as_any()
            .downcast_ref::<UnrealProject>()
            .ok_or("not an Unreal project")?;
        self.spawn_build(ue_project.regenerate_project_files(), "projectfiles")
    }

    pub fn clean_plan(&self) -> Result<Vec<fennec_unreal::clean::CleanTarget>, String> {
        Ok(fennec_unreal::clean::plan(&self.ue_root()?))
    }

    pub fn deep_clean(&self, names: &[String]) -> Result<u64, String> {
        if self.editor_running()
            || self
                .st()
                .build
                .as_ref()
                .is_some_and(ProcessHandle::is_running)
        {
            return Err("close the editor and wait for the build to finish first".into());
        }
        fennec_unreal::clean::execute(&self.ue_root()?, names).map_err(|e| e.to_string())
    }

    pub fn enable_remote_in_project(&self) -> Result<(), String> {
        let project = self.unreal().ok_or("not an Unreal project")?;
        fennec_unreal::config::enable_remote_execution(&project.info().file)
            .map_err(|e| e.to_string())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use fennec_files::Change;

    #[test]
    fn the_monitor_slows_down_without_an_editor() {
        assert_eq!(monitor_interval(true), Duration::from_secs(2));
        assert_eq!(monitor_interval(false), Duration::from_secs(4));
    }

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

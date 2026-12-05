//! The indexer: a background thread that keeps the SQLite cache of one
//! project up to date.
//!
//! Opening an index walks the project once (same exclusions as the tree and
//! search), compares mtime and size with what the database holds and parses
//! only what changed, on a few low-priority worker threads. Afterwards it
//! follows the project watcher. Lookups ([`crate::query`]) use their own
//! connection, so partial results are usable while indexing.

use crate::csharp::parse_csharp;
use crate::store::{self, FileRecord};
use crate::symbols::{FileSymbols, parse_cpp};
use fennec_files::{ChangeKind, ProjectFiles, SubscriptionId, WatchEvent, cloud};
use rusqlite::Connection;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

/// Files the C++ grammar is run on.
pub const CPP_EXTENSIONS: &[&str] = &[
    "h", "hh", "hpp", "hxx", "inl", "ipp", "c", "cc", "cpp", "cxx",
];

/// Larger files (generated code) are recorded without symbols.
const MAX_SOURCE: u64 = 4 * 1024 * 1024;
/// Parsed files are written together, up to this many or this often.
const BATCH_FILES: usize = 100;
const BATCH_TIME: Duration = Duration::from_millis(250);
const MAX_THREADS: usize = 16;

/// Files the C# grammar is run on (`*.Build.cs` and `*.Target.cs` included).
pub const CSHARP_EXTENSIONS: &[&str] = &["cs"];

fn has_extension(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| list.iter().any(|c| c.eq_ignore_ascii_case(e)))
}

pub fn is_cpp_file(path: &Path) -> bool {
    has_extension(path, CPP_EXTENSIONS)
}

pub fn is_csharp_file(path: &Path) -> bool {
    has_extension(path, CSHARP_EXTENSIONS)
}

/// The code folders of an Unreal project, relative to its root: the only
/// ones its index walks (`Content/` holds no code and most of the files).
pub const UNREAL_CODE_ROOTS: &[&str] = &["Source", "Plugins"];

/// Folders never entered under the code roots, at any depth: content and
/// resources of plugins, and build output.
const CODE_SKIPPED_DIRS: &[&str] = &[
    "Content",
    "Resources",
    "Binaries",
    "Intermediate",
    "Saved",
    "DerivedDataCache",
];

/// [`UNREAL_CODE_ROOTS`] under the Unreal project at `root`, for
/// [`IndexOptions::code_roots`].
pub fn unreal_code_roots(root: &Path) -> Vec<PathBuf> {
    UNREAL_CODE_ROOTS.iter().map(|r| root.join(r)).collect()
}

fn is_code_skipped_dir(name: &str) -> bool {
    CODE_SKIPPED_DIRS
        .iter()
        .any(|d| d.eq_ignore_ascii_case(name))
}

/// Whether a project index covers `path` (C++ or C#). The engine headers
/// are C++ only.
pub fn is_indexed_file(path: &Path) -> bool {
    is_cpp_file(path) || is_csharp_file(path)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexOptions {
    /// Parsing threads (setting `index.threads`).
    pub threads: usize,
    /// Macros masked besides the built-in Unreal ones.
    pub extra_macros: Vec<String>,
    /// The folders a project index walks (Unreal projects, see
    /// [`unreal_code_roots`]), without the [`CODE_SKIPPED_DIRS`] under them;
    /// `None` walks the whole project. Read by [`Index::open`] only: the
    /// roots stay those of the opening. Roots outside the project are
    /// ignored.
    pub code_roots: Option<Vec<PathBuf>>,
}

impl Default for IndexOptions {
    fn default() -> Self {
        Self {
            threads: 2,
            extra_macros: Vec::new(),
            code_roots: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum IndexState {
    /// Scanning or parsing.
    Indexing,
    /// Waiting for a build to end.
    Paused,
    /// Up to date.
    Ready,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct IndexStatus {
    pub state: IndexState,
    /// Files parsed in the current run, out of `total`.
    pub done: usize,
    pub total: usize,
    /// Files and symbols in the database (counted when ready).
    pub files: usize,
    pub symbols: usize,
    /// The engine headers, while they are attached to this index.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub engine: Option<Box<IndexStatus>>,
}

#[derive(Debug, thiserror::Error)]
pub enum IndexError {
    #[error("index database: {0}")]
    Database(#[from] rusqlite::Error),
}

type StatusCallback = Arc<dyn Fn(&IndexStatus) + Send + Sync>;

enum Cmd {
    /// Compare the whole project with the database.
    Sync,
    /// Paths reported by the watcher.
    Changes(Vec<(PathBuf, ChangeKind)>),
    /// Empty the database, then sync.
    Rebuild,
    Close,
}

/// What an index covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// A project: every C++ file that is not excluded, followed live.
    Project,
    /// An engine build: the `Public` and `Classes` folders of its sources
    /// and plugins, indexed once and then frozen.
    Engine,
}

pub(crate) struct Inner {
    scope: Scope,
    /// The engine headers consulted after this index (projects only).
    pub(crate) engine: RwLock<Option<Arc<Index>>>,
    pub(crate) root: PathBuf,
    /// The code roots, relative to `root` (`None`: the whole project).
    code_roots: Option<Vec<String>>,
    files: Arc<ProjectFiles>,
    options: RwLock<IndexOptions>,
    pub(crate) reader: Mutex<Connection>,
    pub(crate) paused: AtomicBool,
    closed: AtomicBool,
    /// Bumped to abandon the run in progress (rebuild, close).
    epoch: AtomicU64,
    /// Commands queued or being handled: zero means up to date.
    pending: AtomicUsize,
    done: AtomicUsize,
    total: AtomicUsize,
    /// Files the last run parsed (tests, measurements).
    parsed_last: AtomicUsize,
    on_status: StatusCallback,
}

/// The index of one project. Dropping it stops the thread.
pub struct Index {
    pub(crate) inner: Arc<Inner>,
    tx: Sender<Cmd>,
    thread: Mutex<Option<JoinHandle<()>>>,
    subscription: Mutex<Option<SubscriptionId>>,
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Index {
    /// Opens (or creates) the database at `db_path`, starts indexing `files`
    /// in the background and returns at once. `on_status` is called from the
    /// indexer thread whenever progress changes.
    pub fn open(
        files: Arc<ProjectFiles>,
        db_path: &Path,
        options: IndexOptions,
        on_status: impl Fn(&IndexStatus) + Send + Sync + 'static,
    ) -> Result<Self, IndexError> {
        Self::open_scoped(files, db_path, options, Scope::Project, on_status)
    }

    pub(crate) fn open_scoped(
        files: Arc<ProjectFiles>,
        db_path: &Path,
        options: IndexOptions,
        scope: Scope,
        on_status: impl Fn(&IndexStatus) + Send + Sync + 'static,
    ) -> Result<Self, IndexError> {
        let writer = store::open(db_path)?;
        let reader = store::open_reader(db_path)?;
        let code_roots = match (&options.code_roots, scope) {
            (Some(roots), Scope::Project) => Some(
                roots
                    .iter()
                    .filter_map(|r| files.relative(&files.root().join(r)))
                    .collect(),
            ),
            _ => None,
        };
        let inner = Arc::new(Inner {
            scope,
            engine: RwLock::new(None),
            root: files.root().to_path_buf(),
            code_roots,
            files: files.clone(),
            options: RwLock::new(options),
            reader: Mutex::new(reader),
            paused: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            epoch: AtomicU64::new(0),
            pending: AtomicUsize::new(0),
            done: AtomicUsize::new(0),
            total: AtomicUsize::new(0),
            parsed_last: AtomicUsize::new(0),
            on_status: Arc::new(on_status),
        });
        let (tx, rx) = mpsc::channel();
        let thread = {
            let inner = inner.clone();
            std::thread::Builder::new()
                .name("fennec-index".into())
                .spawn(move || inner.coordinate(&rx, writer))
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?
        };
        let index = Self {
            inner,
            tx,
            thread: Mutex::new(Some(thread)),
            subscription: Mutex::new(None),
        };
        index.send(Cmd::Sync);
        if scope == Scope::Engine {
            // Frozen: no watcher.
            return Ok(index);
        }
        let sub = {
            let tx = index.tx.clone();
            let inner = index.inner.clone();
            files.subscribe(move |event| {
                let cmd = match event {
                    WatchEvent::Rescan => Cmd::Sync,
                    WatchEvent::Changes(changes) => {
                        Cmd::Changes(changes.iter().map(|c| (c.path.clone(), c.kind)).collect())
                    }
                };
                inner.pending.fetch_add(1, Ordering::SeqCst);
                if tx.send(cmd).is_err() {
                    inner.pending.fetch_sub(1, Ordering::SeqCst);
                }
            })
        };
        match sub {
            Ok(id) => *lock(&index.subscription) = Some(id),
            Err(e) => log::warn!(
                "{}: the index will not follow changes: {e}",
                index.inner.root.display()
            ),
        }
        Ok(index)
    }

    fn send(&self, cmd: Cmd) {
        self.inner.pending.fetch_add(1, Ordering::SeqCst);
        if self.tx.send(cmd).is_err() {
            self.inner.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }

    pub fn status(&self) -> IndexStatus {
        self.inner.status()
    }

    /// Pauses (or resumes) parsing, e.g. while a build runs.
    pub fn set_paused(&self, paused: bool) {
        if let Some(engine) = self.engine() {
            engine.set_paused(paused);
        }
        if self.inner.paused.swap(paused, Ordering::SeqCst) != paused {
            self.inner.emit();
        }
    }

    /// Applies new options; thread count and macros take effect on the next
    /// run (an index rebuild is needed for new macros to show in old files).
    /// The code roots are not changed.
    pub fn set_options(&self, options: IndexOptions) {
        if let Some(engine) = self.engine() {
            engine.set_options(options.clone());
        }
        *self
            .inner
            .options
            .write()
            .unwrap_or_else(PoisonError::into_inner) = options;
    }

    /// The macro names masked besides the built-in Unreal ones.
    pub fn extra_macros(&self) -> Vec<String> {
        self.inner
            .options
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .extra_macros
            .clone()
    }

    /// Empties the database and indexes the project again.
    pub fn rebuild(&self) {
        self.inner.epoch.fetch_add(1, Ordering::SeqCst);
        self.send(Cmd::Rebuild);
    }

    /// How many files the last run (sync or watcher batch) had to parse.
    pub fn parsed_in_last_run(&self) -> usize {
        self.inner.parsed_last.load(Ordering::SeqCst)
    }

    /// Whether nothing is queued or being parsed (cheaper than `status`).
    pub fn is_up_to_date(&self) -> bool {
        self.inner.pending.load(Ordering::SeqCst) == 0
    }

    /// Blocks until the index is up to date (tests, measurements).
    pub fn wait_until_ready(&self, timeout: Duration) -> bool {
        let end = Instant::now() + timeout;
        while Instant::now() < end {
            if self.inner.pending.load(Ordering::SeqCst) == 0 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    /// Stops the thread and the watcher subscription. The database stays.
    pub fn close(&self) {
        self.inner.closed.store(true, Ordering::SeqCst);
        self.inner.epoch.fetch_add(1, Ordering::SeqCst);
        if let Some(id) = lock(&self.subscription).take() {
            self.inner.files.unsubscribe(id);
        }
        let _ = self.tx.send(Cmd::Close);
        if let Some(t) = lock(&self.thread).take() {
            let _ = t.join();
        }
    }
}

impl Drop for Index {
    fn drop(&mut self) {
        self.close();
    }
}

/// A source file (C++ or C#) found on disk.
pub(crate) struct Found {
    pub(crate) rel: String,
    pub(crate) abs: PathBuf,
    pub(crate) mtime: i64,
    pub(crate) size: i64,
}

enum Parsed {
    Record(FileRecord),
    /// Unreadable right now: retried at the next sync.
    Skipped,
}

pub(crate) fn mtime_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64)
}

impl Inner {
    pub(crate) fn status(&self) -> IndexStatus {
        let ready = self.pending.load(Ordering::SeqCst) == 0;
        let state = match (ready, self.paused.load(Ordering::SeqCst)) {
            (true, _) => IndexState::Ready,
            (false, true) => IndexState::Paused,
            (false, false) => IndexState::Indexing,
        };
        let (files, symbols) = if ready {
            store::counts(&lock(&self.reader)).unwrap_or((0, 0))
        } else {
            (0, 0)
        };
        let engine = self
            .engine
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|e| Box::new(e.status()));
        IndexStatus {
            state,
            done: self.done.load(Ordering::Relaxed),
            total: self.total.load(Ordering::Relaxed),
            files,
            symbols,
            engine,
        }
    }

    fn emit(&self) {
        (self.on_status)(&self.status());
    }

    fn stale(&self, epoch: u64) -> bool {
        self.closed.load(Ordering::Relaxed) || self.epoch.load(Ordering::Relaxed) != epoch
    }

    /// The indexer thread: handles commands in batches, so a burst of
    /// watcher events or rescans is one pass.
    fn coordinate(&self, rx: &Receiver<Cmd>, mut db: Connection) {
        while let Ok(first) = rx.recv() {
            let mut cmds = vec![first];
            while let Ok(c) = rx.try_recv() {
                cmds.push(c);
            }
            let handled = cmds.len();
            let mut close = false;
            let (mut rebuild, mut sync) = (false, false);
            let mut changes = Vec::new();
            for c in cmds {
                match c {
                    Cmd::Close => close = true,
                    Cmd::Rebuild => rebuild = true,
                    Cmd::Sync => sync = true,
                    Cmd::Changes(mut c) => changes.append(&mut c),
                }
            }
            if close || self.closed.load(Ordering::SeqCst) {
                self.pending.fetch_sub(handled, Ordering::SeqCst);
                break;
            }
            let epoch = self.epoch.load(Ordering::SeqCst);
            if rebuild {
                if let Err(e) = store::clear(&mut db) {
                    log::warn!("{}: cannot empty the index: {e}", self.root.display());
                }
                sync = true;
            }
            if sync {
                self.sync(&mut db, epoch);
            } else if !changes.is_empty() {
                self.apply_changes(&mut db, epoch, changes);
            }
            self.done.store(0, Ordering::Relaxed);
            self.total.store(0, Ordering::Relaxed);
            self.pending.fetch_sub(handled, Ordering::SeqCst);
            self.emit();
        }
    }

    /// Walks the project, compares with the database, indexes the difference.
    fn sync(&self, db: &mut Connection, epoch: u64) {
        if self.scope == Scope::Engine && store::meta_get(db, "complete").as_deref() == Some("1") {
            // Frozen: indexed completely before, the engine build is the
            // same (it is part of the database name).
            return;
        }
        self.emit();
        let found = self.scan(epoch);
        if self.stale(epoch) {
            return;
        }
        let known = match store::known_files(db) {
            Ok(k) => k,
            Err(e) => {
                log::warn!("{}: cannot read the index: {e}", self.root.display());
                return;
            }
        };
        let present: HashSet<&str> = found.iter().map(|f| f.rel.as_str()).collect();
        let removed: Vec<String> = known
            .keys()
            .filter(|k| !present.contains(k.as_str()))
            .cloned()
            .collect();
        let jobs: Vec<Found> = found
            .into_iter()
            .filter(|f| known.get(&f.rel) != Some(&(f.mtime, f.size)))
            .collect();
        self.run(db, epoch, &removed, jobs);
        if self.scope == Scope::Engine && !self.stale(epoch) {
            let _ = store::meta_set(db, "complete", "1");
        }
    }

    /// The C++ and C# files of the project that are not excluded.
    fn scan(&self, epoch: u64) -> Vec<Found> {
        if self.scope == Scope::Engine {
            return crate::engine::scan(&self.root, &|| self.stale(epoch));
        }
        let mut out = Vec::new();
        let exclusions = self.files.exclusions();
        let walker = match &self.code_roots {
            None => Some(exclusions.walk_builder()),
            Some(roots) => {
                // The walker always enters its starting folders.
                let dirs: Vec<PathBuf> = roots
                    .iter()
                    .map(|r| self.root.join(r))
                    .filter(|d| d.is_dir() && !exclusions.is_excluded(d, true))
                    .collect();
                exclusions.walk_builder_in(&dirs, is_code_skipped_dir)
            }
        };
        let Some(walker) = walker else {
            return out;
        };
        for (n, entry) in walker.build().enumerate() {
            if n % 512 == 0 && self.stale(epoch) {
                break;
            }
            let Ok(e) = entry else { continue };
            if !e.file_type().is_some_and(|t| t.is_file()) || !is_indexed_file(e.path()) {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            if cloud::is_cloud_only(&meta) {
                continue;
            }
            let Some(rel) = self.files.relative(e.path()) else {
                continue;
            };
            out.push(Found {
                rel,
                abs: e.path().to_path_buf(),
                mtime: mtime_ms(&meta),
                size: meta.len() as i64,
            });
        }
        out
    }

    /// Whether the file at `rel` is under a code root and not under a
    /// skipped folder there (always true without code roots).
    fn in_code_roots(&self, rel: &str) -> bool {
        let Some(roots) = &self.code_roots else {
            return true;
        };
        let rel = rel.to_lowercase();
        roots.iter().any(|r| {
            rel.strip_prefix(&r.to_lowercase())
                .and_then(|below| below.strip_prefix('/'))
                .is_some_and(|below| {
                    let mut dirs: Vec<&str> = below.split('/').collect();
                    dirs.pop(); // the file name
                    !dirs.iter().any(|d| is_code_skipped_dir(d))
                })
        })
    }

    /// Indexes what the watcher reported.
    fn apply_changes(&self, db: &mut Connection, epoch: u64, changes: Vec<(PathBuf, ChangeKind)>) {
        let exclusions = self.files.exclusions();
        let mut removed = Vec::new();
        let mut removed_dirs = Vec::new();
        let mut seen = HashSet::new();
        let mut jobs = Vec::new();
        for (abs, kind) in changes {
            let Some(rel) = self.files.relative(&abs) else {
                continue;
            };
            if !is_indexed_file(&abs) {
                // A folder that went away takes its files with it.
                if kind == ChangeKind::Removed {
                    removed_dirs.push(format!("{rel}/"));
                }
                continue;
            }
            // The sync does not walk there either.
            if !self.in_code_roots(&rel) {
                continue;
            }
            if !seen.insert(rel.clone()) {
                continue;
            }
            let meta = std::fs::metadata(&abs).ok().filter(|m| m.is_file());
            match meta {
                // Gone, or excluded since (a new ignore rule).
                None => removed.push(rel),
                Some(_) if kind == ChangeKind::Removed || exclusions.is_excluded(&abs, false) => {
                    removed.push(rel);
                }
                Some(m) if cloud::is_cloud_only(&m) => {}
                Some(m) => jobs.push(Found {
                    rel,
                    abs,
                    mtime: mtime_ms(&m),
                    size: m.len() as i64,
                }),
            }
        }
        if !removed_dirs.is_empty()
            && let Ok(known) = store::known_files(db)
        {
            removed.extend(
                known
                    .into_keys()
                    .filter(|p| removed_dirs.iter().any(|d| p.starts_with(d.as_str()))),
            );
        }
        // Nothing to do (folder events, files already excluded): leave the
        // counters of the last real run alone.
        if removed.is_empty() && jobs.is_empty() {
            return;
        }
        self.run(db, epoch, &removed, jobs);
    }

    /// Removes `removed`, then parses `jobs` on the worker threads and
    /// writes the results in batches (so lookups see partial results).
    fn run(&self, db: &mut Connection, epoch: u64, removed: &[String], jobs: Vec<Found>) {
        if !removed.is_empty()
            && let Err(e) = store::apply(db, removed, &[])
        {
            log::warn!("{}: cannot update the index: {e}", self.root.display());
        }
        self.done.store(0, Ordering::Relaxed);
        self.total.store(jobs.len(), Ordering::Relaxed);
        self.parsed_last.store(jobs.len(), Ordering::SeqCst);
        if jobs.is_empty() || self.stale(epoch) {
            return;
        }
        self.emit();
        let (threads, extra) = {
            let o = self.options.read().unwrap_or_else(PoisonError::into_inner);
            (o.threads.clamp(1, MAX_THREADS), o.extra_macros.clone())
        };
        let next = AtomicUsize::new(0);
        let (tx, rx) = mpsc::sync_channel::<Parsed>(64);
        std::thread::scope(|scope| {
            for _ in 0..threads.min(jobs.len()) {
                let tx = tx.clone();
                let (jobs, next, extra) = (&jobs, &next, &extra);
                scope.spawn(move || {
                    lower_priority();
                    loop {
                        while self.paused.load(Ordering::Relaxed) && !self.stale(epoch) {
                            std::thread::sleep(Duration::from_millis(100));
                        }
                        let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else {
                            break;
                        };
                        if self.stale(epoch) || tx.send(parse_file(job, extra)).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            self.write_results(db, &rx);
        });
    }

    fn write_results(&self, db: &mut Connection, rx: &Receiver<Parsed>) {
        let mut batch: Vec<FileRecord> = Vec::new();
        let mut counted = 0;
        let mut last = Instant::now();
        loop {
            match rx.recv_timeout(BATCH_TIME) {
                Ok(Parsed::Record(r)) => {
                    batch.push(r);
                    counted += 1;
                }
                Ok(Parsed::Skipped) => counted += 1,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if batch.len() >= BATCH_FILES || (last.elapsed() >= BATCH_TIME && counted > 0) {
                self.flush(db, &mut batch, counted);
                counted = 0;
                last = Instant::now();
            }
        }
        self.flush(db, &mut batch, counted);
    }

    fn flush(&self, db: &mut Connection, batch: &mut Vec<FileRecord>, counted: usize) {
        if !batch.is_empty()
            && let Err(e) = store::apply(db, &[], batch)
        {
            log::warn!("{}: cannot write to the index: {e}", self.root.display());
        }
        batch.clear();
        if counted > 0 {
            self.done.fetch_add(counted, Ordering::Relaxed);
            self.emit();
        }
    }
}

fn parse_file(job: &Found, extra_macros: &[String]) -> Parsed {
    let parsed = if job.size as u64 > MAX_SOURCE {
        FileSymbols::default()
    } else {
        match std::fs::read(&job.abs) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                if is_csharp_file(&job.abs) {
                    parse_csharp(&text)
                } else {
                    parse_cpp(&text, extra_macros)
                }
            }
            Err(_) => return Parsed::Skipped,
        }
    };
    Parsed::Record(FileRecord {
        path: job.rel.clone(),
        mtime: job.mtime,
        size: job.size,
        parsed,
    })
}

/// Indexing must not slow down the editor or a build.
#[cfg(windows)]
fn lower_priority() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    // SAFETY: the pseudo handle of the calling thread is always valid.
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

#[cfg(not(windows))]
fn lower_priority() {}

#[cfg(test)]
#[path = "indexer_tests.rs"]
mod tests;

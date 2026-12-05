//! Keeps the vectors of a project in step with its files (spec, "Schedule").
//!
//! The first pass is started by the user ([`EmbeddingPipeline::prepare`]);
//! once it completed (`prepared` in the store), opening the project and the
//! watcher's changes update the vectors in the background: only chunks whose
//! hash changed are embedded again, chunks that moved keep their vector and
//! get their new lines, removed ones are dropped. A file whose modification
//! date and size match the stamp stored with its chunks is not even read
//! (the hashes decide for the others). One worker thread per
//! project; it waits for the symbol index to be up to date, pauses during
//! builds and stops after the current batch when cancelled.

use crate::chunks::{self, Chunk};
use crate::runtime::{ModelServer, RuntimeError};
use crate::vectors::{FileStamp, StoredChunk, VectorStore};
use fennec_files::{ProjectFiles, SubscriptionId, WatchEvent};
use fennec_index::Index;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Inputs per embeddings request. With `--parallel 2 -b 2048` the server
/// works through them two at a time; a request stays well under a second.
pub const BATCH: usize = 32;
/// Embedded chunks written to the store together (a block's worth).
const FLUSH: usize = 1024;
/// How often a waiting worker looks again (index busy, model downloading).
const POLL: Duration = Duration::from_millis(100);
const MODEL_POLL: Duration = Duration::from_secs(2);
/// Halvings of a chunk the server refuses. After three, the input is
/// about 350 characters: a server that refuses it is broken.
const SHORTEN_TRIES: usize = 3;
/// Version of the chunking ([`chunks`]): bump it when the chunks of an
/// unchanged file change, so the stamps of the store are forgotten and the
/// next pass reads every file again (embedding only the new chunks).
const CHUNKING: &str = "1";

/// The first half of `text`, cut at a line end when there is one.
fn first_half(text: &str) -> &str {
    let mut mid = text.len() / 2;
    while !text.is_char_boundary(mid) {
        mid -= 1;
    }
    match text[..mid].rfind('\n') {
        Some(i) if i > mid / 2 => &text[..i],
        _ => &text[..mid],
    }
}

/// Turns prompted inputs into vectors ([`ModelServer::embed`], or a fake in
/// tests).
pub trait Embedder: Send + Sync {
    fn embed(&self, inputs: &[String]) -> Result<Vec<Vec<f32>>, RuntimeError>;
}

impl Embedder for ModelServer {
    fn embed(&self, inputs: &[String]) -> Result<Vec<Vec<f32>>, RuntimeError> {
        ModelServer::embed(self, inputs)
    }
}

/// The files of a project and their chunks.
pub trait ChunkSource: Send + Sync {
    /// Every file to embed, relative to the root, `/`-separated.
    fn files(&self) -> Vec<String>;
    /// [`ChunkSource::files`] with the stamp of each file, when known
    /// (read along with the list where that costs nothing).
    fn files_stamped(&self) -> Vec<(String, Option<FileStamp>)> {
        self.files()
            .into_iter()
            .map(|f| {
                let stamp = self.stamp(&f);
                (f, stamp)
            })
            .collect()
    }
    /// The modification date and size of `file`, without reading it.
    /// `None` (the default) when unknown: the file is always read.
    fn stamp(&self, _file: &str) -> Option<FileStamp> {
        None
    }
    /// The chunks of `file` as it is now; `None` when it is gone or no
    /// longer embedded.
    fn chunks(&self, file: &str) -> Option<Vec<Chunk>>;
    /// Whether [`ChunkSource::chunks`] reflects the files (the index is up
    /// to date).
    fn is_ready(&self) -> bool;
    /// The text of `file`, for the excerpts of search results.
    fn text(&self, _file: &str) -> Option<String> {
        None
    }
}

/// A project as the index and the file layer see it.
pub struct ProjectSource {
    files: Arc<ProjectFiles>,
    index: Arc<Index>,
}

impl ProjectSource {
    pub fn new(files: Arc<ProjectFiles>, index: Arc<Index>) -> Self {
        Self { files, index }
    }
}

/// Whether a file of the project is embedded: indexed code, or a text file
/// cut into windows.
pub fn is_embedded_file(rel: &str) -> bool {
    fennec_index::is_indexed_file(Path::new(rel)) || chunks::is_text_file(rel)
}

/// Whether the file's content can be read here: not a cloud placeholder,
/// and for a text file not over [`chunks::MAX_TEXT_FILE_BYTES`].
fn readable(rel: &str, meta: &std::fs::Metadata) -> bool {
    meta.is_file()
        && !fennec_files::cloud::is_cloud_only(meta)
        && (!chunks::is_text_file(rel) || meta.len() <= chunks::MAX_TEXT_FILE_BYTES)
}

impl ChunkSource for ProjectSource {
    fn files(&self) -> Vec<String> {
        self.files_stamped().into_iter().map(|(f, _)| f).collect()
    }

    /// One walk; the metadata comes with the directory listing.
    fn files_stamped(&self) -> Vec<(String, Option<FileStamp>)> {
        let mut out = Vec::new();
        for entry in self.files.exclusions().walk_builder().build() {
            let Ok(e) = entry else { continue };
            if !e.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let Some(rel) = self.files.relative(e.path()) else {
                continue;
            };
            if !is_embedded_file(&rel) {
                continue;
            }
            if let Ok(m) = e.metadata()
                && readable(&rel, &m)
            {
                out.push((rel, FileStamp::of(&m)));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    fn stamp(&self, file: &str) -> Option<FileStamp> {
        let meta = std::fs::symlink_metadata(self.files.root().join(file)).ok()?;
        FileStamp::of(&meta)
    }

    fn chunks(&self, file: &str) -> Option<Vec<Chunk>> {
        if !is_embedded_file(file) {
            return None;
        }
        let path = self.files.root().join(file);
        let meta = std::fs::metadata(&path).ok()?;
        if !readable(file, &meta) || self.files.exclusions().is_excluded(&path, false) {
            return None;
        }
        let bytes = std::fs::read(&path).ok()?;
        let source = String::from_utf8_lossy(&bytes);
        Some(if fennec_index::is_indexed_file(&path) {
            chunks::code_chunks(file, &source, &self.index.symbols_in_file(file))
        } else {
            chunks::text_chunks(file, &source)
        })
    }

    fn is_ready(&self) -> bool {
        self.index.is_up_to_date()
    }

    fn text(&self, file: &str) -> Option<String> {
        let path = self.files.root().join(file);
        let meta = std::fs::metadata(&path).ok()?;
        if !meta.is_file() || fennec_files::cloud::is_cloud_only(&meta) {
            return None;
        }
        let bytes = std::fs::read(&path).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SemanticState {
    /// No first pass completed: search offers "Prepare".
    NotPrepared,
    /// Waiting for the symbol index to be up to date.
    Waiting,
    /// Comparing the files with the store, then embedding.
    Running,
    /// A build or a Play launched by Fennec is running.
    Paused,
    /// The model is being downloaded (or must be): resumes once it is.
    NeedsModel,
    /// Up to date.
    Ready,
    /// Stopped on an error (`error`); "Prepare" tries again.
    Failed,
}

/// What the status bar and the Search view show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SemanticStatus {
    pub state: SemanticState,
    /// A first pass completed once: updates run by themselves.
    pub prepared: bool,
    /// Chunks embedded in the current run, out of `total`.
    pub done: usize,
    pub total: usize,
    /// Seconds left in the current run, once the rate is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub eta_seconds: Option<u64>,
    /// Chunks in the store.
    pub chunks: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub error: Option<String>,
}

type OnStatus = dyn Fn(&SemanticStatus) + Send + Sync;
type OnNeedsModel = dyn Fn() + Send + Sync;

/// A semantic search result.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SemanticHit {
    /// Relative to the project root, `/`-separated.
    pub file: String,
    /// First line of the chunk (its comment or macro above the name), 1-based.
    pub line: u32,
    pub end_line: u32,
    /// Qualified name, or the file name for a window of a text file.
    pub name: String,
    /// `SymbolKind::as_str()` or `window`.
    pub kind: String,
    pub score: f32,
    /// A few lines from the start of the chunk.
    pub excerpt: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum SearchError {
    #[error(transparent)]
    Runtime(#[from] RuntimeError),
    #[error("vector store: {0}")]
    Store(#[from] rusqlite::Error),
}

/// Lines shown under a result.
pub const EXCERPT_LINES: usize = 3;
const EXCERPT_CHARS: usize = 160;

/// Lines that say nothing in an excerpt: comment delimiters (`/**`, `*/`)
/// and Unreal reflection macros (`UCLASS(BlueprintType)`).
fn is_noise(line: &str) -> bool {
    if line.chars().all(|c| matches!(c, '/' | '*')) {
        return true;
    }
    let head: String = line
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    head.len() > 1
        && head.starts_with('U')
        && head[1..].chars().all(|c| c.is_ascii_uppercase())
        && line[head.len()..].trim_start().starts_with('(')
}

/// The first [`EXCERPT_LINES`] lines of `start..=end` (1-based) that say
/// something, trimmed and shortened.
pub fn excerpt(lines: &[String], start: u32, end: u32) -> Vec<String> {
    let from = (start.max(1) - 1) as usize;
    let to = (end as usize).min(lines.len());
    lines
        .get(from..to.max(from))
        .unwrap_or_default()
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !is_noise(l))
        .take(EXCERPT_LINES)
        .map(|l| match l.char_indices().nth(EXCERPT_CHARS) {
            Some((i, _)) => format!("{}…", &l[..i]),
            None => l.to_string(),
        })
        .collect()
}

/// Work asked of the worker, merged while it is busy.
#[derive(Default)]
struct Queue {
    /// Empty the store first.
    rebuild: bool,
    /// Full pass that marks the store prepared (the user asked).
    prepare: bool,
    /// Full pass, only if already prepared (project open, rescan).
    sync: bool,
    /// Files the watcher reported, only if already prepared.
    files: BTreeSet<String>,
}

impl Queue {
    fn is_empty(&self) -> bool {
        !self.rebuild && !self.prepare && !self.sync && self.files.is_empty()
    }

    /// Asked by the user: runs even when updates are held.
    fn is_asked(&self) -> bool {
        self.rebuild || self.prepare
    }
}

struct Shared {
    source: Arc<dyn ChunkSource>,
    embedder: Arc<dyn Embedder>,
    queue: Mutex<Queue>,
    wake: Condvar,
    paused: AtomicBool,
    cancel: AtomicBool,
    /// Stopped by the user: the updates the watcher asks for are kept in
    /// the queue but wait for the next "Prepare" or "Rebuild".
    held: AtomicBool,
    closed: AtomicBool,
    status: Mutex<SemanticStatus>,
    on_status: Box<OnStatus>,
    on_needs_model: Box<OnNeedsModel>,
    /// Where the store is, and a connection for searches (the worker has
    /// its own).
    store_path: std::path::PathBuf,
    model: String,
    dims: usize,
    reader: Mutex<Option<VectorStore>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The semantic search vectors of one project, kept up to date by a worker
/// thread. Dropping it stops the worker after its current batch.
pub struct EmbeddingPipeline {
    shared: Arc<Shared>,
    watch: Option<(Arc<ProjectFiles>, SubscriptionId)>,
}

impl EmbeddingPipeline {
    /// Opens the store at `store_path` and starts the worker. When the store
    /// was prepared before, an update pass starts at once; otherwise nothing
    /// runs until [`EmbeddingPipeline::prepare`].
    pub fn start(
        source: Arc<dyn ChunkSource>,
        embedder: Arc<dyn Embedder>,
        store_path: &Path,
        model: &str,
        dims: usize,
        on_status: impl Fn(&SemanticStatus) + Send + Sync + 'static,
        on_needs_model: impl Fn() + Send + Sync + 'static,
    ) -> rusqlite::Result<Self> {
        let mut store = VectorStore::open(store_path, model, dims)?;
        store.keep_stamps_of(CHUNKING)?;
        let prepared = store.is_prepared()?;
        let status = SemanticStatus {
            state: if prepared {
                SemanticState::Ready
            } else {
                SemanticState::NotPrepared
            },
            prepared,
            done: 0,
            total: 0,
            eta_seconds: None,
            chunks: store.len()?,
            error: None,
        };
        let shared = Arc::new(Shared {
            source,
            embedder,
            queue: Mutex::new(Queue {
                sync: prepared,
                ..Queue::default()
            }),
            wake: Condvar::new(),
            paused: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            held: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            status: Mutex::new(status),
            on_status: Box::new(on_status),
            on_needs_model: Box::new(on_needs_model),
            store_path: store_path.to_path_buf(),
            model: model.to_string(),
            dims,
            reader: Mutex::new(None),
        });
        {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("fennec-embed".into())
                .spawn(move || Worker { shared, store }.run())
                .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        }
        Ok(Self {
            shared,
            watch: None,
        })
    }

    /// [`EmbeddingPipeline::start`] for a project: chunks from `index`, and
    /// the watcher of `files` drives the updates.
    pub fn for_project(
        files: Arc<ProjectFiles>,
        index: Arc<Index>,
        embedder: Arc<dyn Embedder>,
        store_path: &Path,
        on_status: impl Fn(&SemanticStatus) + Send + Sync + 'static,
        on_needs_model: impl Fn() + Send + Sync + 'static,
    ) -> rusqlite::Result<Self> {
        let source = Arc::new(ProjectSource::new(files.clone(), index));
        let mut pipeline = Self::start(
            source,
            embedder,
            store_path,
            crate::EMBEDDING_MODEL.sha256,
            crate::vectors::EMBEDDING_DIMS,
            on_status,
            on_needs_model,
        )?;
        let shared = Arc::downgrade(&pipeline.shared);
        let watched = files.clone();
        let sub = files.subscribe(move |event| {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            let mut q = lock(&shared.queue);
            match event {
                WatchEvent::Rescan => q.sync = true,
                WatchEvent::Changes(changes) => q.files.extend(
                    changes
                        .iter()
                        .filter_map(|c| watched.relative(&c.path))
                        .filter(|rel| is_embedded_file(rel)),
                ),
            }
            drop(q);
            shared.wake.notify_all();
        });
        match sub {
            Ok(id) => pipeline.watch = Some((files, id)),
            Err(e) => log::warn!("semantic search will not follow changes: {e}"),
        }
        Ok(pipeline)
    }

    /// Starts (or resumes) the first pass, or checks every file again.
    pub fn prepare(&self) {
        self.push(|q| q.prepare = true);
    }

    /// Checks every file again (a rescan), if prepared.
    pub fn sync(&self) {
        self.push(|q| q.sync = true);
    }

    /// Updates the chunks of `files` (relative paths), if prepared.
    pub fn files_changed(&self, files: impl IntoIterator<Item = String>) {
        self.push(|q| q.files.extend(files));
    }

    /// Deletes the vectors and starts the first pass again.
    pub fn rebuild(&self) {
        self.shared.cancel.store(true, Ordering::SeqCst);
        self.push(|q| {
            q.rebuild = true;
            q.prepare = true;
        });
    }

    /// Stops after the current batch; what is done is kept. The updates
    /// that follow (files changed, rescans) wait for the next
    /// [`EmbeddingPipeline::prepare`] or [`EmbeddingPipeline::rebuild`]:
    /// otherwise the first change would start them again at once.
    pub fn cancel(&self) {
        let mut q = lock(&self.shared.queue);
        *q = Queue::default();
        self.shared.held.store(true, Ordering::SeqCst);
        self.shared.cancel.store(true, Ordering::SeqCst);
        drop(q);
        self.shared.wake.notify_all();
    }

    /// Pauses (or resumes) between batches, e.g. while a build runs.
    pub fn set_paused(&self, paused: bool) {
        if self.shared.paused.swap(paused, Ordering::SeqCst) != paused {
            let _q = lock(&self.shared.queue);
            self.shared.wake.notify_all();
        }
    }

    pub fn status(&self) -> SemanticStatus {
        lock(&self.shared.status).clone()
    }

    /// The chunks closest to `query` (best first, [`crate::vectors::TOP_K`]
    /// at most), from what is embedded so far: usable during the first
    /// pass. Blocking: embeds the query (loading the model if needed), then
    /// scans the store.
    pub fn search(&self, query: &str) -> Result<Vec<SemanticHit>, SearchError> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let input = [chunks::query_prompt(query)];
        let mut retried = false;
        let vector = loop {
            match self.shared.embedder.embed(&input) {
                Ok(mut v) if v.len() == 1 => break v.remove(0),
                Ok(_) => {
                    return Err(SearchError::Runtime(RuntimeError::Request(
                        "unexpected embeddings reply".into(),
                    )));
                }
                // The server died: the next request relaunches it.
                Err(RuntimeError::Exited(_)) if !retried => retried = true,
                Err(RuntimeError::NotInstalled) => {
                    (self.shared.on_needs_model)();
                    return Err(SearchError::Runtime(RuntimeError::NotInstalled));
                }
                Err(e) => return Err(SearchError::Runtime(e)),
            }
        };
        let hits = {
            let mut reader = lock(&self.shared.reader);
            if reader.is_none() {
                *reader = Some(VectorStore::open(
                    &self.shared.store_path,
                    &self.shared.model,
                    self.shared.dims,
                )?);
            }
            reader.as_ref().expect("reader").search(&vector)?
        };
        let mut texts: HashMap<String, Option<Vec<String>>> = HashMap::new();
        Ok(hits
            .into_iter()
            .map(|h| {
                let lines = texts.entry(h.chunk.file.clone()).or_insert_with(|| {
                    self.shared
                        .source
                        .text(&h.chunk.file)
                        .map(|t| t.lines().map(str::to_string).collect())
                });
                let excerpt = lines.as_deref().map_or_else(Vec::new, |l| {
                    excerpt(l, h.chunk.start_line, h.chunk.end_line)
                });
                SemanticHit {
                    file: h.chunk.file,
                    line: h.chunk.start_line,
                    end_line: h.chunk.end_line,
                    name: h.chunk.name,
                    kind: h.chunk.kind,
                    score: h.score,
                    excerpt,
                }
            })
            .collect())
    }

    fn push(&self, f: impl FnOnce(&mut Queue)) {
        let mut q = lock(&self.shared.queue);
        f(&mut q);
        drop(q);
        self.shared.wake.notify_all();
    }
}

impl Drop for EmbeddingPipeline {
    fn drop(&mut self) {
        if let Some((files, id)) = self.watch.take() {
            files.unsubscribe(id);
        }
        self.shared.closed.store(true, Ordering::SeqCst);
        self.shared.cancel.store(true, Ordering::SeqCst);
        let _q = lock(&self.shared.queue);
        self.shared.wake.notify_all();
    }
}

/// Why a run stopped early.
enum Stop {
    /// Cancelled, closed, or the server was stopped by Fennec.
    Interrupted,
    Failed(String),
}

impl From<rusqlite::Error> for Stop {
    fn from(e: rusqlite::Error) -> Self {
        Stop::Failed(format!("vector store: {e}"))
    }
}

/// What a file needs: chunks to embed, chunks that only moved, stale ones.
#[derive(Debug, Default, PartialEq)]
struct FileDiff {
    embed: Vec<Chunk>,
    moved: Vec<(i64, u32, u32)>,
    removed: Vec<i64>,
}

/// Pairs the new chunks of a file with the stored ones by text hash.
fn diff(new: Vec<Chunk>, old: Vec<StoredChunk>) -> FileDiff {
    let mut by_hash: HashMap<i64, Vec<StoredChunk>> = HashMap::new();
    for c in old.into_iter().rev() {
        by_hash.entry(c.hash).or_default().push(c);
    }
    let mut out = FileDiff::default();
    for c in new {
        match by_hash.get_mut(&c.hash()).and_then(Vec::pop) {
            Some(o) if (o.start_line, o.end_line) != (c.start_line, c.end_line) => {
                out.moved.push((o.id, c.start_line, c.end_line));
            }
            Some(_) => {}
            None => out.embed.push(c),
        }
    }
    out.removed = by_hash.into_values().flatten().map(|o| o.id).collect();
    out.removed.sort_unstable();
    out
}

struct Worker {
    shared: Arc<Shared>,
    store: VectorStore,
}

impl Worker {
    fn run(mut self) {
        while let Some(job) = self.next_job() {
            let result = self.handle(job);
            let prepared = self.store.is_prepared().unwrap_or(false);
            let chunks = self.store.len().unwrap_or(0);
            self.update(|s| {
                s.prepared = prepared;
                s.chunks = chunks;
                s.eta_seconds = None;
                match &result {
                    Ok(()) | Err(Stop::Interrupted) => {
                        s.error = None;
                        s.state = if prepared {
                            SemanticState::Ready
                        } else {
                            SemanticState::NotPrepared
                        };
                    }
                    Err(Stop::Failed(e)) => {
                        log::warn!("semantic search: {e}");
                        s.state = SemanticState::Failed;
                        s.error = Some(e.clone());
                    }
                }
                s.done = 0;
                s.total = 0;
            });
        }
    }

    /// Waits for work; `None` once closed.
    fn next_job(&self) -> Option<Queue> {
        let mut q = lock(&self.shared.queue);
        loop {
            if self.shared.closed.load(Ordering::SeqCst) {
                return None;
            }
            if q.is_asked() {
                self.shared.held.store(false, Ordering::SeqCst);
            }
            if !q.is_empty() && !self.shared.held.load(Ordering::SeqCst) {
                // Under the queue lock: a cancel after this point stops the
                // job, one before it emptied the queue.
                self.shared.cancel.store(false, Ordering::SeqCst);
                return Some(std::mem::take(&mut *q));
            }
            q = self
                .shared
                .wake
                .wait(q)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn handle(&mut self, job: Queue) -> Result<(), Stop> {
        if job.rebuild {
            self.store.clear()?;
            let chunks = self.store.len()?;
            self.update(|s| {
                s.prepared = false;
                s.chunks = chunks;
            });
        }
        let prepared = self.store.is_prepared()?;
        let full = job.prepare || (job.sync && prepared);
        if !full && !(prepared && !job.files.is_empty()) {
            return Ok(());
        }
        self.wait_for_source()?;
        self.update(|s| {
            s.state = SemanticState::Running;
            s.done = 0;
            s.total = 0;
            s.eta_seconds = None;
            s.error = None;
        });
        let files: Vec<(String, Option<FileStamp>)> = if full {
            let files = self.shared.source.files_stamped();
            let keep: BTreeSet<&str> = files.iter().map(|(f, _)| f.as_str()).collect();
            for gone in self.store.known_files()? {
                if !keep.contains(gone.as_str()) {
                    self.store.remove_file(&gone)?;
                }
            }
            files
        } else {
            // Taken before reading: a change after it shows next time.
            job.files
                .into_iter()
                .map(|f| {
                    let stamp = self.shared.source.stamp(&f);
                    (f, stamp)
                })
                .collect()
        };
        let mut pending = Vec::new();
        // Stamps of the files read: recorded once their chunks are stored.
        let mut stamped = Vec::new();
        let mut waiting = Vec::new();
        for (n, (file, stamp)) in files.into_iter().enumerate() {
            if n % 64 == 0 {
                self.check_interrupted()?;
            }
            // Same date and size as when its chunks were stored: not read.
            if stamp.is_some() && stamp == self.store.stamp(&file)? {
                continue;
            }
            let new = self.shared.source.chunks(&file);
            if new.is_none() {
                // Gone, or no longer embedded.
                self.store.remove_file(&file)?;
                continue;
            }
            let d = diff(new.unwrap_or_default(), self.store.chunks_of_file(&file)?);
            self.store.remove(&d.removed)?;
            self.store.set_lines(&d.moved)?;
            if let Some(stamp) = stamp {
                if d.embed.is_empty() {
                    stamped.push((file, stamp));
                } else {
                    waiting.push((file, stamp));
                }
            }
            pending.extend(d.embed);
        }
        self.store.set_stamps(&stamped)?;
        self.embed_all(pending)?;
        self.store.set_stamps(&waiting)?;
        if job.prepare {
            self.store.set_prepared()?;
        }
        Ok(())
    }

    fn embed_all(&mut self, pending: Vec<Chunk>) -> Result<(), Stop> {
        let total = pending.len();
        let chunks = self.store.len()?;
        self.update(|s| {
            s.total = total;
            s.done = 0;
            s.chunks = chunks;
        });
        let mut buffer: Vec<(Chunk, Vec<f32>)> = Vec::new();
        let mut done = 0;
        // The rate is measured from the end of the first batch, which
        // includes loading the model.
        let mut clock: Option<(Instant, usize)> = None;
        let mut result = Ok(());
        for batch in pending.chunks(BATCH) {
            if let Err(stop) = self.wait_while_paused() {
                result = Err(stop);
                break;
            }
            match self.embed_split(batch) {
                Ok(vectors) => buffer.extend(vectors),
                Err(stop) => {
                    result = Err(stop);
                    break;
                }
            }
            done += batch.len();
            if buffer.len() >= FLUSH {
                self.store.insert(&buffer)?;
                buffer.clear();
            }
            let eta = match clock {
                None => {
                    clock = Some((Instant::now(), done));
                    None
                }
                Some((t, at)) if done > at => {
                    let rate = (done - at) as f64 / t.elapsed().as_secs_f64().max(1e-3);
                    Some(((total - done) as f64 / rate).ceil() as u64)
                }
                Some(_) => None,
            };
            let chunks = self.store.len()? + buffer.len();
            self.update(|s| {
                s.state = SemanticState::Running;
                s.done = done;
                s.eta_seconds = eta;
                s.chunks = chunks;
            });
            if self.interrupted() {
                result = Err(Stop::Interrupted);
                break;
            }
        }
        // What is embedded is kept, even when stopping.
        self.store.insert(&buffer)?;
        result
    }

    /// Embeds a batch; on a request error (the server refuses an input too
    /// long for its batch with a 500) the batch is split, and a single chunk
    /// the server refuses is embedded from the start of its text.
    fn embed_split(&self, batch: &[Chunk]) -> Result<Vec<(Chunk, Vec<f32>)>, Stop> {
        let inputs: Vec<String> = batch.iter().map(Chunk::document).collect();
        match self.embed_retrying(&inputs) {
            Ok(vectors) => Ok(batch.iter().cloned().zip(vectors).collect()),
            Err(RuntimeError::Request(_)) if batch.len() > 1 => {
                let (a, b) = batch.split_at(batch.len() / 2);
                let mut out = self.embed_split(a)?;
                out.extend(self.embed_split(b)?);
                Ok(out)
            }
            Err(RuntimeError::Request(e)) => self.embed_shortened(&batch[0], e),
            Err(RuntimeError::Stopped) => Err(Stop::Interrupted),
            Err(e) => Err(Stop::Failed(e.to_string())),
        }
    }

    /// A chunk the server refused (more tokens than its batch: some code
    /// runs under 1.3 characters per token): its text is halved, up to
    /// [`SHORTEN_TRIES`] times. The chunk is stored whole, with its own hash,
    /// so it is not embedded again by the next pass.
    fn embed_shortened(
        &self,
        chunk: &Chunk,
        mut error: String,
    ) -> Result<Vec<(Chunk, Vec<f32>)>, Stop> {
        let mut text = chunk.text.as_str();
        for _ in 0..SHORTEN_TRIES {
            text = first_half(text);
            match self.embed_retrying(&[chunks::document_prompt(text)]) {
                Ok(mut v) if v.len() == 1 => return Ok(vec![(chunk.clone(), v.remove(0))]),
                Ok(_) => break,
                Err(RuntimeError::Request(e)) => error = e,
                Err(RuntimeError::Stopped) => return Err(Stop::Interrupted),
                Err(e) => return Err(Stop::Failed(e.to_string())),
            }
        }
        Err(Stop::Failed(format!(
            "{error} ({}, {}:{})",
            chunk.name, chunk.file, chunk.start_line
        )))
    }

    /// One request, again once if the server died (the next request
    /// relaunches it), and waiting while the model is not installed.
    fn embed_retrying(&self, inputs: &[String]) -> Result<Vec<Vec<f32>>, RuntimeError> {
        let mut retried = false;
        let mut asked_download = false;
        loop {
            match self.shared.embedder.embed(inputs) {
                Err(RuntimeError::Exited(_)) if !retried => retried = true,
                Err(RuntimeError::NotInstalled) => {
                    if !asked_download {
                        asked_download = true;
                        (self.shared.on_needs_model)();
                    }
                    self.update(|s| s.state = SemanticState::NeedsModel);
                    let end = Instant::now() + MODEL_POLL;
                    while Instant::now() < end {
                        if self.interrupted() {
                            return Err(RuntimeError::Stopped);
                        }
                        std::thread::sleep(POLL);
                    }
                }
                other => return other,
            }
        }
    }

    fn interrupted(&self) -> bool {
        self.shared.cancel.load(Ordering::SeqCst) || self.shared.closed.load(Ordering::SeqCst)
    }

    fn check_interrupted(&self) -> Result<(), Stop> {
        if self.interrupted() {
            Err(Stop::Interrupted)
        } else {
            Ok(())
        }
    }

    /// Blocks while a build runs; the state goes back to running after.
    fn wait_while_paused(&self) -> Result<(), Stop> {
        if !self.shared.paused.load(Ordering::SeqCst) {
            return self.check_interrupted();
        }
        self.update(|s| s.state = SemanticState::Paused);
        let mut q = lock(&self.shared.queue);
        while self.shared.paused.load(Ordering::SeqCst) && !self.interrupted() {
            q = self
                .shared
                .wake
                .wait_timeout(q, POLL)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        drop(q);
        self.check_interrupted()?;
        self.update(|s| s.state = SemanticState::Running);
        Ok(())
    }

    /// Blocks until the index is up to date (and not paused).
    fn wait_for_source(&self) -> Result<(), Stop> {
        loop {
            self.check_interrupted()?;
            let paused = self.shared.paused.load(Ordering::SeqCst);
            if !paused && self.shared.source.is_ready() {
                return Ok(());
            }
            self.update(|s| {
                s.state = if paused {
                    SemanticState::Paused
                } else {
                    SemanticState::Waiting
                };
            });
            std::thread::sleep(POLL);
        }
    }

    fn update(&self, f: impl FnOnce(&mut SemanticStatus)) {
        let snapshot = {
            let mut s = lock(&self.shared.status);
            let before = s.clone();
            f(&mut s);
            (*s != before).then(|| s.clone())
        };
        if let Some(s) = snapshot {
            (self.shared.on_status)(&s);
        }
    }
}

#[cfg(test)]
#[path = "pipeline_tests.rs"]
mod tests;

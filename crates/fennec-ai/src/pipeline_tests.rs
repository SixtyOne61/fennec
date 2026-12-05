use super::*;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::AtomicUsize;

const DIMS: usize = 8;
const MODEL: &str = "fake-model";
const WAIT: Duration = Duration::from_secs(10);

fn chunk(file: &str, name: &str, line: u32, version: u32) -> Chunk {
    Chunk {
        file: file.into(),
        start_line: line,
        end_line: line + 3,
        name: name.into(),
        kind: "function".into(),
        text: format!("function {name} v{version}"),
    }
}

/// Files and their chunks, edited by the tests.
#[derive(Default)]
struct FakeSource {
    files: Mutex<BTreeMap<String, Vec<Chunk>>>,
    busy: AtomicBool,
    /// Stamps given by [`ChunkSource::stamp`]; files without one have none.
    stamps: Mutex<BTreeMap<String, FileStamp>>,
    /// Calls to [`ChunkSource::chunks`] (file reads).
    reads: AtomicUsize,
}

impl FakeSource {
    fn with(files: &[(&str, usize)]) -> Arc<Self> {
        let s = Arc::new(Self::default());
        for &(file, n) in files {
            s.set(
                file,
                (0..n)
                    .map(|i| chunk(file, &format!("F{i}"), i as u32 * 10 + 1, 0))
                    .collect(),
            );
        }
        s
    }

    fn set(&self, file: &str, chunks: Vec<Chunk>) {
        lock(&self.files).insert(file.into(), chunks);
    }

    fn remove(&self, file: &str) {
        lock(&self.files).remove(file);
    }

    /// Gives `file` a stamp from a date.
    fn stamp_at(&self, file: &str, modified: i64) {
        lock(&self.stamps).insert(
            file.into(),
            FileStamp {
                modified,
                size: 100,
            },
        );
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

impl ChunkSource for FakeSource {
    fn files(&self) -> Vec<String> {
        lock(&self.files).keys().cloned().collect()
    }

    fn chunks(&self, file: &str) -> Option<Vec<Chunk>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        lock(&self.files).get(file).cloned()
    }

    fn stamp(&self, file: &str) -> Option<FileStamp> {
        lock(&self.stamps).get(file).copied()
    }

    fn is_ready(&self) -> bool {
        !self.busy.load(Ordering::SeqCst)
    }

    /// Line `n` of every file reads `{file} line {n}`.
    fn text(&self, file: &str) -> Option<String> {
        lock(&self.files)
            .contains_key(file)
            .then(|| (1..=500).map(|n| format!("{file} line {n}\n")).collect())
    }
}

/// Answers each input with a vector derived from its text. Requests can be
/// held back (`permits`) and failures scripted.
#[derive(Default)]
struct FakeEmbedder {
    inputs: Mutex<Vec<String>>,
    calls: AtomicUsize,
    /// `None`: no limit. Each request takes one.
    permits: Mutex<Option<usize>>,
    granted: Condvar,
    /// Errors returned by the next requests, in order.
    failures: Mutex<Vec<RuntimeError>>,
    /// Requests with more inputs than this fail as "too large".
    max_inputs: Mutex<Option<usize>>,
    /// Requests with an input longer than this fail as "too large".
    max_chars: Mutex<Option<usize>>,
    /// Vector returned for a query (a request of one `task:` input).
    answer: Mutex<Option<Vec<f32>>>,
    /// Size of the vectors, [`DIMS`] when zero.
    dims: AtomicUsize,
}

impl FakeEmbedder {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn held() -> Arc<Self> {
        let e = Self::new();
        *lock(&e.permits) = Some(0);
        e
    }

    fn grant(&self, n: usize) {
        if let Some(p) = lock(&self.permits).as_mut() {
            *p += n;
        }
        self.granted.notify_all();
    }

    fn release(&self) {
        *lock(&self.permits) = None;
        self.granted.notify_all();
    }

    fn embedded(&self) -> usize {
        lock(&self.inputs).len()
    }

    fn texts(&self) -> Vec<String> {
        lock(&self.inputs).clone()
    }
}

fn vector_of(text: &str) -> Vec<f32> {
    vector_with(text, DIMS)
}

fn vector_with(text: &str, dims: usize) -> Vec<f32> {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    let h = hasher.finish();
    let mut v: Vec<f32> = (0..dims)
        .map(|i| (h.rotate_left(i as u32 * 8) & 0xff) as f32 - 127.5)
        .collect();
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter_mut().for_each(|x| *x /= n);
    v
}

impl Embedder for FakeEmbedder {
    fn embed(&self, inputs: &[String]) -> Result<Vec<Vec<f32>>, RuntimeError> {
        {
            let mut p = lock(&self.permits);
            while *p == Some(0) {
                p = self.granted.wait(p).unwrap_or_else(PoisonError::into_inner);
            }
            if let Some(n) = p.as_mut() {
                *n -= 1;
            }
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        {
            let mut f = lock(&self.failures);
            if !f.is_empty() {
                return Err(f.remove(0));
            }
        }
        if lock(&self.max_inputs).is_some_and(|m| inputs.len() > m) {
            return Err(RuntimeError::Request(
                "HTTP status server error (500)".into(),
            ));
        }
        if lock(&self.max_chars).is_some_and(|m| inputs.iter().any(|i| i.len() > m)) {
            return Err(RuntimeError::Request(
                "HTTP status server error (500)".into(),
            ));
        }
        lock(&self.inputs).extend(inputs.iter().cloned());
        let dims = match self.dims.load(Ordering::SeqCst) {
            0 => DIMS,
            n => n,
        };
        if let Some(v) = lock(&self.answer).clone()
            && inputs.len() == 1
            && inputs[0].starts_with("task:")
        {
            return Ok(vec![v]);
        }
        Ok(inputs.iter().map(|i| vector_with(i, dims)).collect())
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    path: std::path::PathBuf,
    source: Arc<FakeSource>,
    embedder: Arc<FakeEmbedder>,
    needs_model: Arc<AtomicUsize>,
    states: Arc<Mutex<Vec<SemanticState>>>,
}

impl Fixture {
    fn new(source: Arc<FakeSource>, embedder: Arc<FakeEmbedder>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self {
            path: dir.path().join("v.db"),
            _dir: dir,
            source,
            embedder,
            needs_model: Arc::new(AtomicUsize::new(0)),
            states: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn start(&self) -> EmbeddingPipeline {
        let states = self.states.clone();
        let needs = self.needs_model.clone();
        EmbeddingPipeline::start(
            self.source.clone(),
            self.embedder.clone(),
            &self.path,
            MODEL,
            DIMS,
            move |s| {
                let mut v = lock(&states);
                if v.last() != Some(&s.state) {
                    v.push(s.state);
                }
            },
            move || {
                needs.fetch_add(1, Ordering::SeqCst);
            },
        )
        .unwrap()
    }

    fn store(&self) -> VectorStore {
        VectorStore::open(&self.path, MODEL, DIMS).unwrap()
    }

    fn saw(&self, state: SemanticState) -> bool {
        lock(&self.states).contains(&state)
    }
}

fn eventually(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + WAIT;
    while Instant::now() < end {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for: {what}");
}

fn wait_state(p: &EmbeddingPipeline, state: SemanticState) -> SemanticStatus {
    let end = Instant::now() + WAIT;
    loop {
        let last = p.status();
        if last.state == state {
            return last;
        }
        assert!(
            Instant::now() < end,
            "timed out waiting for {state:?}: {last:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Holds for a moment and checks `f` stays true.
fn stays(what: &str, f: impl Fn() -> bool) {
    for _ in 0..30 {
        assert!(f(), "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn nothing_runs_until_prepare_then_everything_is_embedded() {
    let fx = Fixture::new(
        FakeSource::with(&[("A.cpp", 50), ("B.cpp", 30)]),
        FakeEmbedder::new(),
    );
    let p = fx.start();
    assert_eq!(p.status().state, SemanticState::NotPrepared);
    p.sync();
    p.files_changed(["A.cpp".to_string()]);
    stays("not prepared: no embedding", || fx.embedder.embedded() == 0);

    p.prepare();
    let s = wait_state(&p, SemanticState::Ready);
    assert!(s.prepared);
    assert_eq!(s.chunks, 80);
    assert_eq!((s.done, s.total), (0, 0), "the counters reset after a run");
    assert_eq!(fx.embedder.embedded(), 80);
    assert_eq!(
        fx.embedder.calls.load(Ordering::SeqCst),
        80usize.div_ceil(BATCH),
        "requests of BATCH inputs"
    );
    assert!(fx.saw(SemanticState::Running));
    assert!(fx.embedder.texts()[0].starts_with("title: none | text: "));

    let store = fx.store();
    assert!(store.is_prepared().unwrap());
    let hits = store
        .search(&vector_of(&chunks::document_prompt("function F7 v0")))
        .unwrap();
    assert_eq!(hits[0].chunk.name, "F7");
}

#[test]
fn updates_embed_only_what_changed() {
    let fx = Fixture::new(
        FakeSource::with(&[("A.cpp", 5), ("B.cpp", 3), ("C.cpp", 2)]),
        FakeEmbedder::new(),
    );
    let p = fx.start();
    p.prepare();
    wait_state(&p, SemanticState::Ready);
    assert_eq!(fx.embedder.embedded(), 10);

    // A: F1 edited, F4 moved down, F2 removed. B: deleted. D: new.
    let mut a: Vec<Chunk> = (0..5)
        .map(|i| chunk("A.cpp", &format!("F{i}"), i * 10 + 1, 0))
        .collect();
    a[1] = chunk("A.cpp", "F1", 11, 1);
    a[4].start_line = 100;
    a[4].end_line = 103;
    a.remove(2);
    fx.source.set("A.cpp", a);
    fx.source.remove("B.cpp");
    fx.source.set("D.cpp", vec![chunk("D.cpp", "G", 1, 0)]);
    p.files_changed(["A.cpp", "B.cpp", "D.cpp"].map(String::from));

    eventually("update", || fx.embedder.embedded() == 12);
    let s = wait_state(&p, SemanticState::Ready);
    stays("nothing else embedded", || fx.embedder.embedded() == 12);
    let new: Vec<String> = fx.embedder.texts()[10..].to_vec();
    assert!(new[0].ends_with("function F1 v1"), "{new:?}");
    assert!(new[1].ends_with("function G v0"), "{new:?}");
    assert_eq!(s.chunks, 4 + 2 + 1);

    let store = fx.store();
    assert_eq!(store.files().unwrap(), ["A.cpp", "C.cpp", "D.cpp"]);
    let lines: Vec<(String, u32, u32)> = store
        .chunks_of_file("A.cpp")
        .unwrap()
        .into_iter()
        .map(|c| (c.name, c.start_line, c.end_line))
        .collect();
    assert_eq!(
        lines,
        [
            ("F0".into(), 1, 4),
            ("F1".into(), 11, 14),
            ("F3".into(), 31, 34),
            ("F4".into(), 100, 103)
        ],
        "moved chunks keep their vector and get their lines"
    );
}

#[test]
fn a_prepared_store_is_brought_up_to_date_on_open() {
    let fx = Fixture::new(FakeSource::with(&[("A.cpp", 4)]), FakeEmbedder::new());
    {
        let p = fx.start();
        p.prepare();
        wait_state(&p, SemanticState::Ready);
    }
    // Edited while the project was closed.
    fx.source.set(
        "A.cpp",
        vec![chunk("A.cpp", "F0", 1, 0), chunk("A.cpp", "N", 50, 0)],
    );
    let p = fx.start();
    eventually("update on open", || fx.embedder.embedded() == 5);
    let s = wait_state(&p, SemanticState::Ready);
    assert_eq!(s.chunks, 2);
    assert!(s.prepared);
}

#[test]
fn it_waits_for_the_index() {
    let fx = Fixture::new(FakeSource::with(&[("A.cpp", 3)]), FakeEmbedder::new());
    fx.source.busy.store(true, Ordering::SeqCst);
    let p = fx.start();
    p.prepare();
    wait_state(&p, SemanticState::Waiting);
    stays("nothing before the index is ready", || {
        fx.embedder.embedded() == 0
    });
    fx.source.busy.store(false, Ordering::SeqCst);
    wait_state(&p, SemanticState::Ready);
    assert_eq!(fx.embedder.embedded(), 3);
}

#[test]
fn a_cancelled_update_waits_for_prepare_before_running_again() {
    let fx = Fixture::new(FakeSource::with(&[("A.cpp", 3)]), FakeEmbedder::new());
    {
        let p = fx.start();
        p.prepare();
        wait_state(&p, SemanticState::Ready);
    }
    // Opened while the index works: the update waits for it.
    fx.source.busy.store(true, Ordering::SeqCst);
    fx.source.set("A.cpp", vec![chunk("A.cpp", "N", 1, 0)]);
    let p = fx.start();
    wait_state(&p, SemanticState::Waiting);

    p.cancel();
    wait_state(&p, SemanticState::Ready);
    // The watcher keeps reporting changes and the index finishes.
    p.files_changed(["A.cpp".to_string()]);
    p.sync();
    fx.source.busy.store(false, Ordering::SeqCst);
    stays("held after the cancel", || {
        p.status().state == SemanticState::Ready && fx.embedder.embedded() == 3
    });

    p.prepare();
    eventually("resumed", || fx.embedder.embedded() == 4);
    wait_state(&p, SemanticState::Ready);
}

#[test]
fn a_build_pauses_between_batches_and_resumes() {
    let fx = Fixture::new(
        FakeSource::with(&[("A.cpp", BATCH * 4)]),
        FakeEmbedder::held(),
    );
    let p = fx.start();
    p.prepare();
    fx.embedder.grant(1);
    eventually("first batch", || p.status().done == BATCH);
    p.set_paused(true);
    fx.embedder.release();
    let s = wait_state(&p, SemanticState::Paused);
    let at = fx.embedder.embedded();
    assert!(at == BATCH || at == 2 * BATCH, "{at}");
    assert_eq!(s.total, BATCH * 4);
    stays("paused", || {
        fx.embedder.embedded() == at && p.status().state == SemanticState::Paused
    });

    p.set_paused(false);
    let s = wait_state(&p, SemanticState::Ready);
    assert_eq!(fx.embedder.embedded(), BATCH * 4);
    assert_eq!(s.chunks, BATCH * 4);
}

#[test]
fn a_pause_before_the_pass_holds_it() {
    let fx = Fixture::new(FakeSource::with(&[("A.cpp", 3)]), FakeEmbedder::new());
    let p = fx.start();
    p.set_paused(true);
    p.prepare();
    wait_state(&p, SemanticState::Paused);
    stays("paused", || fx.embedder.embedded() == 0);
    p.set_paused(false);
    wait_state(&p, SemanticState::Ready);
}

#[test]
fn cancel_keeps_what_is_done_and_prepare_resumes() {
    let fx = Fixture::new(
        FakeSource::with(&[("A.cpp", BATCH * 3)]),
        FakeEmbedder::held(),
    );
    let p = fx.start();
    p.prepare();
    fx.embedder.grant(1);
    eventually("first batch", || p.status().done == BATCH);
    p.cancel();
    fx.embedder.release();
    let s = wait_state(&p, SemanticState::NotPrepared);
    let kept = fx.embedder.embedded();
    assert!(kept == BATCH || kept == 2 * BATCH, "{kept}");
    assert_eq!(s.chunks, kept, "embedded chunks are stored");
    assert!(!s.prepared);
    stays("cancelled", || fx.embedder.embedded() == kept);

    p.prepare();
    let s = wait_state(&p, SemanticState::Ready);
    assert_eq!(
        fx.embedder.embedded(),
        BATCH * 3,
        "only the rest is embedded"
    );
    assert_eq!(s.chunks, BATCH * 3);
    assert!(s.prepared);
}

#[test]
fn rebuild_deletes_the_vectors_and_starts_again() {
    let fx = Fixture::new(FakeSource::with(&[("A.cpp", 10)]), FakeEmbedder::new());
    let p = fx.start();
    p.prepare();
    wait_state(&p, SemanticState::Ready);
    p.rebuild();
    eventually("second pass", || fx.embedder.embedded() == 20);
    let s = wait_state(&p, SemanticState::Ready);
    assert_eq!(s.chunks, 10);
    assert!(s.prepared);
    assert_eq!(fx.store().len().unwrap(), 10);
}

#[test]
fn a_crashed_server_is_retried_once() {
    let fx = Fixture::new(FakeSource::with(&[("A.cpp", 3)]), FakeEmbedder::new());
    lock(&fx.embedder.failures).push(RuntimeError::Exited("gone".into()));
    let p = fx.start();
    p.prepare();
    wait_state(&p, SemanticState::Ready);
    assert_eq!(fx.embedder.embedded(), 3);

    // Twice in a row: the run stops on the error.
    lock(&fx.embedder.failures).extend([
        RuntimeError::Exited("gone".into()),
        RuntimeError::Exited("gone again".into()),
    ]);
    p.rebuild();
    let s = wait_state(&p, SemanticState::Failed);
    assert!(s.error.unwrap().contains("gone again"));
    assert!(!s.prepared);
    p.prepare();
    wait_state(&p, SemanticState::Ready);
}

#[test]
fn a_batch_the_server_refuses_is_split() {
    let fx = Fixture::new(FakeSource::with(&[("A.cpp", 20)]), FakeEmbedder::new());
    *lock(&fx.embedder.max_inputs) = Some(6);
    let p = fx.start();
    p.prepare();
    let s = wait_state(&p, SemanticState::Ready);
    assert_eq!(s.chunks, 20);
    assert_eq!(fx.embedder.embedded(), 20);

    // A server that refuses everything: the run fails instead of skipping
    // every chunk.
    *lock(&fx.embedder.max_inputs) = Some(0);
    p.rebuild();
    let s = wait_state(&p, SemanticState::Failed);
    assert!(s.error.unwrap().contains("500"));
}

#[test]
fn a_chunk_too_long_for_the_server_is_embedded_from_its_start() {
    let source = FakeSource::with(&[("A.cpp", 3)]);
    let mut long = chunk("A.cpp", "Long", 100, 0);
    long.text = (0..60)
        .map(|i| format!("line {i:03}\n"))
        .collect::<String>();
    let mut chunks = source.chunks("A.cpp").unwrap();
    chunks.push(long.clone());
    source.set("A.cpp", chunks);
    let fx = Fixture::new(source, FakeEmbedder::new());
    // Fits once halved twice (about 120 characters plus the prompt).
    *lock(&fx.embedder.max_chars) = Some(200);
    let p = fx.start();
    p.prepare();
    let s = wait_state(&p, SemanticState::Ready);
    assert_eq!(s.chunks, 4);
    let stored = fx.store().chunks_of_file("A.cpp").unwrap();
    let kept = stored.iter().find(|c| c.name == "Long").unwrap();
    assert_eq!(
        kept.hash,
        long.hash(),
        "stored with the hash of the whole chunk"
    );
    assert!(
        fx.embedder
            .texts()
            .iter()
            .any(|t| t.starts_with("title: none | text: line 000") && t.len() <= 200),
        "the start of the text was embedded"
    );

    // Stable: a new pass embeds nothing.
    let before = fx.embedder.embedded();
    p.prepare();
    stays("nothing embedded again", || {
        fx.embedder.embedded() == before
    });
    wait_state(&p, SemanticState::Ready);
}

#[test]
fn unchanged_files_are_not_read_again() {
    let fx = Fixture::new(
        FakeSource::with(&[("A.cpp", 3), ("B.cpp", 2), ("C.cpp", 1)]),
        FakeEmbedder::new(),
    );
    fx.source.stamp_at("A.cpp", 1);
    fx.source.stamp_at("B.cpp", 1);
    // C.cpp has no stamp: always read.
    let p = fx.start();
    p.prepare();
    wait_state(&p, SemanticState::Ready);
    assert_eq!(fx.source.reads(), 3);
    assert_eq!(fx.embedder.embedded(), 6);

    // A pass with nothing changed reads only the file without a stamp.
    p.sync();
    eventually("second pass", || fx.source.reads() == 4);
    wait_state(&p, SemanticState::Ready);
    stays("nothing else read", || fx.source.reads() == 4);

    // B edited (new date): read, and only its new chunk embedded.
    fx.source.set(
        "B.cpp",
        vec![chunk("B.cpp", "F0", 1, 0), chunk("B.cpp", "N", 50, 0)],
    );
    fx.source.stamp_at("B.cpp", 2);
    // A changed with the same date and size: trusted, not read.
    fx.source.set("A.cpp", vec![chunk("A.cpp", "X", 1, 0)]);
    p.sync();
    eventually("third pass", || fx.source.reads() == 6);
    let s = wait_state(&p, SemanticState::Ready);
    stays("A not read", || fx.source.reads() == 6);
    assert_eq!(fx.embedder.embedded(), 7, "only B's new chunk");
    assert_eq!(s.chunks, 3 + 2 + 1);

    // Files the watcher reports are checked the same way.
    p.files_changed(["A.cpp".to_string(), "B.cpp".to_string()]);
    stays("stamps unchanged: nothing read", || fx.source.reads() == 6);

    // A deleted file loses its chunks and its stamp.
    fx.source.remove("B.cpp");
    lock(&fx.source.stamps).remove("B.cpp");
    p.sync();
    eventually("B removed", || {
        fx.store().files().unwrap() == ["A.cpp", "C.cpp"]
    });
    wait_state(&p, SemanticState::Ready);
    assert_eq!(fx.store().stamp("B.cpp").unwrap(), None);
    assert!(fx.store().stamp("A.cpp").unwrap().is_some());
}

#[test]
fn a_file_is_stamped_only_once_its_chunks_are_stored() {
    let fx = Fixture::new(
        FakeSource::with(&[("A.cpp", BATCH * 3)]),
        FakeEmbedder::held(),
    );
    fx.source.stamp_at("A.cpp", 1);
    let p = fx.start();
    p.prepare();
    fx.embedder.grant(1);
    eventually("first batch", || p.status().done == BATCH);
    p.cancel();
    fx.embedder.release();
    wait_state(&p, SemanticState::NotPrepared);
    assert_eq!(fx.store().stamp("A.cpp").unwrap(), None, "not all stored");

    p.prepare();
    wait_state(&p, SemanticState::Ready);
    assert_eq!(fx.source.reads(), 2, "read again to finish it");
    assert_eq!(fx.embedder.embedded(), BATCH * 3);
    assert!(fx.store().stamp("A.cpp").unwrap().is_some());
}

#[test]
fn a_new_chunking_version_forgets_the_stamps() {
    let fx = Fixture::new(FakeSource::with(&[("A.cpp", 2)]), FakeEmbedder::new());
    fx.source.stamp_at("A.cpp", 1);
    {
        let p = fx.start();
        p.prepare();
        wait_state(&p, SemanticState::Ready);
    }
    {
        let mut store = fx.store();
        assert!(store.stamp("A.cpp").unwrap().is_some());
        store.keep_stamps_of("older").unwrap();
        assert_eq!(store.stamp("A.cpp").unwrap(), None);
    }
    // Opened by this version: the file is read again, nothing re-embedded.
    let p = fx.start();
    eventually("read on open", || fx.source.reads() == 2);
    wait_state(&p, SemanticState::Ready);
    assert_eq!(fx.embedder.embedded(), 2);
}

#[test]
fn first_half_cuts_at_a_line_end() {
    assert_eq!(first_half("aaaa\nbbbb\ncccc\ndddd"), "aaaa\nbbbb");
    assert_eq!(first_half("abcdef"), "abc");
    assert_eq!(first_half("ééé"), "é");
}

#[test]
fn a_missing_model_asks_for_the_download_and_waits() {
    let fx = Fixture::new(FakeSource::with(&[("A.cpp", 3)]), FakeEmbedder::new());
    lock(&fx.embedder.failures).extend([RuntimeError::NotInstalled, RuntimeError::NotInstalled]);
    let p = fx.start();
    p.prepare();
    wait_state(&p, SemanticState::NeedsModel);
    wait_state(&p, SemanticState::Ready);
    assert_eq!(fx.needs_model.load(Ordering::SeqCst), 1, "asked once");
    assert_eq!(fx.embedder.embedded(), 3);
}

#[test]
fn a_stopped_server_ends_the_run_quietly() {
    let fx = Fixture::new(FakeSource::with(&[("A.cpp", 3)]), FakeEmbedder::new());
    lock(&fx.embedder.failures).push(RuntimeError::Stopped);
    let p = fx.start();
    p.prepare();
    eventually("request", || fx.embedder.calls.load(Ordering::SeqCst) == 1);
    let s = wait_state(&p, SemanticState::NotPrepared);
    assert!(s.error.is_none());
}

#[test]
fn chunks_are_paired_by_hash() {
    let old = |id, name: &str, line, version| {
        let c = chunk("A.cpp", name, line, version);
        StoredChunk {
            id,
            file: c.file.clone(),
            start_line: c.start_line,
            end_line: c.end_line,
            name: c.name.clone(),
            kind: c.kind.clone(),
            hash: c.hash(),
        }
    };
    // Two identical chunks (same text): one kept, one dropped.
    let d = diff(
        vec![chunk("A.cpp", "X", 1, 0), chunk("A.cpp", "Y", 20, 1)],
        vec![old(1, "X", 1, 0), old(2, "X", 9, 0), old(3, "Y", 20, 0)],
    );
    assert_eq!(d.embed, [chunk("A.cpp", "Y", 20, 1)]);
    assert!(d.moved.is_empty());
    assert_eq!(d.removed, [2, 3]);
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

#[test]
fn a_project_is_embedded_and_followed_through_its_watcher() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Game");
    write(
        &root,
        "Source/Game/Hero.cpp",
        "// Makes the hero jump.\nvoid AHero::Jump()\n{\n\tVelocity.Z = 600.f;\n}\n",
    );
    write(&root, "README.md", "# Game\n\nA small game.\n");
    write(&root, "Binaries/Skip.cpp", "void Skipped()\n{\n}\n");
    write(&root, "Content/Hero.uasset", "binary");
    let files = Arc::new(ProjectFiles::new(&root, &[], &[]));
    let index = Arc::new(
        Index::open(
            files.clone(),
            &tmp.path().join("index.db"),
            Default::default(),
            |_| {},
        )
        .unwrap(),
    );
    let embedder = FakeEmbedder::new();
    embedder
        .dims
        .store(crate::vectors::EMBEDDING_DIMS, Ordering::SeqCst);
    let store_path = tmp.path().join("v.db");
    let p = EmbeddingPipeline::for_project(
        files.clone(),
        index.clone(),
        embedder.clone(),
        &store_path,
        |_| {},
        || {},
    )
    .unwrap();
    p.prepare();
    let s = wait_state(&p, SemanticState::Ready);
    assert_eq!(s.chunks, 2);
    let store = VectorStore::open(
        &store_path,
        crate::EMBEDDING_MODEL.sha256,
        crate::vectors::EMBEDDING_DIMS,
    )
    .unwrap();
    assert_eq!(
        store.files().unwrap(),
        ["README.md", "Source/Game/Hero.cpp"],
        "excluded folders and other files are left out"
    );
    assert_eq!(
        store.chunks_of_file("Source/Game/Hero.cpp").unwrap()[0].name,
        "AHero::Jump"
    );

    write(
        &root,
        "Source/Game/Hero.cpp",
        "// Makes the hero jump.\nvoid AHero::Jump()\n{\n\tVelocity.Z = 600.f;\n}\n\nvoid AHero::Land()\n{\n\tbLanded = true;\n}\n",
    );
    std::fs::remove_file(root.join("README.md")).unwrap();
    eventually("watcher update", || {
        store.files().unwrap() == ["Source/Game/Hero.cpp"]
            && store.chunks_of_file("Source/Game/Hero.cpp").unwrap().len() == 2
    });
    wait_state(&p, SemanticState::Ready);
    assert_eq!(embedder.embedded(), 3, "only AHero::Land is new");
}

#[test]
fn search_finds_the_closest_chunks_with_an_excerpt() {
    let source = FakeSource::with(&[("A.cpp", 5)]);
    // Texts of B differ from A's (version 1).
    source.set(
        "B.cpp",
        (0..5)
            .map(|i| chunk("B.cpp", &format!("F{i}"), i * 10 + 1, 1))
            .collect(),
    );
    let fx = Fixture::new(source, FakeEmbedder::new());
    let p = fx.start();
    assert!(
        p.search("anything").unwrap().is_empty(),
        "nothing embedded yet"
    );
    p.prepare();
    wait_state(&p, SemanticState::Ready);

    // The fake embeds the query to the vector of the chunk with the same
    // prompted text: make the query the document of B.cpp F3.
    let target = chunk("B.cpp", "F3", 31, 1);
    let query_vector = vector_of(&target.document());
    *lock(&fx.embedder.answer) = Some(query_vector);
    let hits = p.search("where does B jump").unwrap();
    assert_eq!(hits.len(), 10);
    assert_eq!(
        (hits[0].file.as_str(), hits[0].name.as_str()),
        ("B.cpp", "F3")
    );
    assert_eq!((hits[0].line, hits[0].end_line), (31, 34));
    assert_eq!(
        hits[0].excerpt,
        ["B.cpp line 31", "B.cpp line 32", "B.cpp line 33"]
    );
    assert!(hits.windows(2).all(|w| w[0].score >= w[1].score));
    assert_eq!(
        fx.embedder.texts().last().unwrap(),
        "task: code retrieval | query: where does B jump"
    );
    assert!(p.search("   ").unwrap().is_empty());
}

#[test]
fn search_reports_a_missing_model_and_asks_for_it() {
    let fx = Fixture::new(FakeSource::with(&[("A.cpp", 2)]), FakeEmbedder::new());
    let p = fx.start();
    lock(&fx.embedder.failures).push(RuntimeError::NotInstalled);
    assert!(matches!(
        p.search("jump"),
        Err(SearchError::Runtime(RuntimeError::NotInstalled))
    ));
    assert_eq!(fx.needs_model.load(Ordering::SeqCst), 1);
    // A crash is retried once.
    lock(&fx.embedder.failures).push(RuntimeError::Exited("gone".into()));
    assert!(p.search("jump").is_ok());
}

#[test]
fn excerpts_skip_blank_lines_and_shorten_long_ones() {
    let lines: Vec<String> = ["", "  // Jumps.", "", "void Jump()", "{", "}"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(excerpt(&lines, 1, 6), ["// Jumps.", "void Jump()", "{"]);
    assert_eq!(excerpt(&lines, 5, 99), ["{", "}"]);
    assert!(excerpt(&lines, 50, 60).is_empty());
    let noisy: Vec<String> = [
        "/**",
        " * Deals damage.",
        " */",
        "UFUNCTION(BlueprintCallable)",
        "void Hit();",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(excerpt(&noisy, 1, 5), ["* Deals damage.", "void Hit();"]);
    let long = vec!["x".repeat(400)];
    let e = excerpt(&long, 1, 1);
    assert_eq!(e[0].chars().count(), 161);
    assert!(e[0].ends_with('…'));
}

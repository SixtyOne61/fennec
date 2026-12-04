//! The per-project handle shared by the tree, fuzzy search, text search
//! and (2b) the index.

use crate::cloud::is_cloud_only;
use crate::debounce::{Change, ChangeKind, WatchEvent};
use crate::exclusions::IGNORE_FILES;
use crate::listing::{FolderEntry, list_folder};
use crate::search::is_binary_name;
use crate::watcher::Watcher;
use crate::{Exclusions, FileList, FileUse, FilesError};
use ignore::WalkState;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};

type Subscriber = Arc<dyn Fn(&WatchEvent) + Send + Sync>;

/// Returned by [`ProjectFiles::subscribe`], for [`ProjectFiles::unsubscribe`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubscriptionId(u64);

/// Files of one open project. Creating it does no I/O; the watcher starts
/// with the first subscriber or the first use of the fuzzy list, and stops
/// on [`ProjectFiles::close`] or drop.
pub struct ProjectFiles {
    shared: Arc<Shared>,
    watcher: Mutex<Option<Watcher>>,
}

struct Shared {
    root: PathBuf,
    exclusions: RwLock<Arc<Exclusions>>,
    /// The file list of fuzzy search and text search. `None` until first
    /// used, and again after the exclusions change.
    fuzzy: RwLock<Option<FileList>>,
    /// Held while walking, so two first uses walk once.
    building: Mutex<()>,
    subscribers: Mutex<Vec<(SubscriptionId, Subscriber)>>,
    next_id: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl std::fmt::Debug for ProjectFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectFiles")
            .field("root", &self.shared.root)
            .finish_non_exhaustive()
    }
}

impl ProjectFiles {
    /// `exclude` / `fuzzy_exclude`: settings `files.exclude` and
    /// `files.fuzzy_exclude` (see [`Exclusions::new`]).
    pub fn new(root: impl Into<PathBuf>, exclude: &[String], fuzzy_exclude: &[String]) -> Self {
        let root = root.into();
        let exclusions = Exclusions::new(&root, exclude, fuzzy_exclude);
        Self {
            shared: Arc::new(Shared {
                root,
                exclusions: RwLock::new(Arc::new(exclusions)),
                fuzzy: RwLock::new(None),
                building: Mutex::new(()),
                subscribers: Mutex::new(Vec::new()),
                next_id: AtomicU64::new(0),
            }),
            watcher: Mutex::new(None),
        }
    }

    pub fn root(&self) -> &Path {
        &self.shared.root
    }

    /// Current exclusions, e.g. for text search's walker
    /// ([`Exclusions::walk_builder`]).
    pub fn exclusions(&self) -> Arc<Exclusions> {
        self.shared.exclusions()
    }

    /// New exclusion settings: the fuzzy list is dropped (walked again on
    /// next use) and subscribers get [`WatchEvent::Rescan`].
    pub fn set_exclusions(&self, exclude: &[String], fuzzy_exclude: &[String]) {
        let ex = Exclusions::new(&self.shared.root, exclude, fuzzy_exclude);
        *self
            .shared
            .exclusions
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(ex);
        *self.shared.fuzzy_mut() = None;
        self.shared.notify(&WatchEvent::Rescan);
    }

    /// `/`-separated path relative to the root, `None` outside it.
    pub fn relative(&self, path: &Path) -> Option<String> {
        relative(&self.shared.root, path)
    }

    /// Lists one folder (`rel` relative to the root, empty for the root).
    /// Excluded entries are flagged, not hidden. Only metadata is read.
    pub fn list_folder(&self, rel: &Path) -> Result<Vec<FolderEntry>, FilesError> {
        if rel
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(FilesError::OutsideProject(rel.to_path_buf()));
        }
        let ex = self.exclusions();
        let dir = self.shared.root.join(rel);
        let excluded = ex.is_excluded(rel, true);
        Ok(list_folder(&ex, &dir, excluded)?)
    }

    /// Starts the watcher if it is not running. Idempotent.
    pub fn watch(&self) -> Result<(), FilesError> {
        let mut w = lock(&self.watcher);
        if w.is_none() {
            let keep = {
                let shared = self.shared.clone();
                // Drop events inside excluded folders at once (`Intermediate/`
                // churns during builds). Excluded files still go through, so
                // the tree can show them dimmed.
                move |p: &Path| {
                    p.parent()
                        .is_none_or(|d| !shared.exclusions().is_excluded(d, true))
                }
            };
            let deliver = {
                let shared = self.shared.clone();
                move |event| shared.deliver(event)
            };
            *w = Some(Watcher::start(&self.shared.root, keep, deliver)?);
        }
        Ok(())
    }

    pub fn is_watching(&self) -> bool {
        lock(&self.watcher).is_some()
    }

    /// Calls `f` with every debounced batch, on the watcher thread, after
    /// the fuzzy list was updated. Starts the watcher.
    pub fn subscribe(
        &self,
        f: impl Fn(&WatchEvent) + Send + Sync + 'static,
    ) -> Result<SubscriptionId, FilesError> {
        self.watch()?;
        let id = SubscriptionId(self.shared.next_id.fetch_add(1, Ordering::Relaxed));
        lock(&self.shared.subscribers).push((id, Arc::new(f)));
        Ok(id)
    }

    pub fn unsubscribe(&self, id: SubscriptionId) {
        lock(&self.shared.subscribers).retain(|(i, _)| *i != id);
    }

    /// Runs `f` on the fuzzy file list, walking the project first if needed
    /// (blocking: call it off the UI thread). Starts the watcher, which then
    /// keeps the list up to date.
    pub fn with_fuzzy_list<R>(&self, f: impl FnOnce(&FileList) -> R) -> R {
        if let Err(e) = self.watch() {
            log::warn!(
                "{}: {e}; the file list will not follow changes",
                self.root().display()
            );
        }
        loop {
            if let Some(list) = self.shared.fuzzy().as_ref() {
                return f(list);
            }
            let _building = lock(&self.shared.building);
            if self.shared.fuzzy().is_none() {
                let list = build_list(&self.exclusions(), &self.shared.root);
                *self.shared.fuzzy_mut() = Some(list);
            }
        }
    }

    /// The next files text search reads, at most `max`, after the path
    /// `after` (see [`FileList::searchable_after`]). Walks the project first
    /// if needed, like [`ProjectFiles::with_fuzzy_list`] (blocking). The list
    /// is only read while the batch is copied: watcher updates do not wait
    /// for a search.
    pub fn searchable_files(&self, after: Option<&str>, max: usize) -> Vec<String> {
        let mut out = Vec::with_capacity(max.min(1024));
        self.with_fuzzy_list(|l| l.searchable_after(after, max, &mut out));
        out
    }

    pub fn is_fuzzy_list_ready(&self) -> bool {
        self.shared.fuzzy().is_some()
    }

    /// Stops the watcher, frees the fuzzy list and drops subscribers.
    /// The handle can be used again afterwards (everything restarts lazily).
    pub fn close(&self) {
        lock(&self.watcher).take();
        *self.shared.fuzzy_mut() = None;
        lock(&self.shared.subscribers).clear();
    }
}

impl Drop for ProjectFiles {
    fn drop(&mut self) {
        self.close();
    }
}

impl Shared {
    fn exclusions(&self) -> Arc<Exclusions> {
        self.exclusions
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn fuzzy(&self) -> std::sync::RwLockReadGuard<'_, Option<FileList>> {
        self.fuzzy.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn fuzzy_mut(&self) -> std::sync::RwLockWriteGuard<'_, Option<FileList>> {
        self.fuzzy.write().unwrap_or_else(PoisonError::into_inner)
    }

    fn notify(&self, event: &WatchEvent) {
        let subs: Vec<Subscriber> = lock(&self.subscribers)
            .iter()
            .map(|(_, s)| s.clone())
            .collect();
        for s in subs {
            s(event);
        }
    }

    /// On the watcher thread: ignore files, fuzzy list, then subscribers.
    fn deliver(&self, event: WatchEvent) {
        let ex = self.exclusions();
        let event = match event {
            WatchEvent::Changes(changes) => {
                let edited = ignore_file_folders(&changes);
                if edited.is_empty() {
                    WatchEvent::Changes(changes)
                } else {
                    for dir in edited {
                        ex.invalidate(dir);
                    }
                    WatchEvent::Rescan
                }
            }
            WatchEvent::Rescan => WatchEvent::Rescan,
        };
        self.update_fuzzy(&ex, &event);
        self.notify(&event);
    }

    fn update_fuzzy(&self, ex: &Exclusions, event: &WatchEvent) {
        if self.fuzzy().is_none() {
            return;
        }
        match event {
            WatchEvent::Rescan => {
                let _building = lock(&self.building);
                let list = build_list(ex, &self.root);
                let mut fuzzy = self.fuzzy_mut();
                if fuzzy.is_some() {
                    *fuzzy = Some(list);
                }
            }
            WatchEvent::Changes(changes) => {
                // Disk checks first, then a short write lock.
                let ops = fuzzy_ops(ex, &self.root, changes);
                if let Some(list) = self.fuzzy_mut().as_mut() {
                    for op in ops {
                        match op {
                            Op::Add(rel, uses) => list.insert_as(&rel, uses),
                            Op::Remove(rel) => list.remove(&rel),
                        };
                    }
                }
            }
        }
    }
}

/// Folders whose ignore files changed.
fn ignore_file_folders(changes: &[Change]) -> Vec<&Path> {
    changes
        .iter()
        .filter(|c| {
            c.path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| IGNORE_FILES.iter().any(|i| i.eq_ignore_ascii_case(n)))
        })
        .filter_map(|c| c.path.parent())
        .collect()
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let mut out = String::new();
    for c in rel.components() {
        let Component::Normal(n) = c else {
            return None;
        };
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(n.to_str()?);
    }
    (!out.is_empty()).then_some(out)
}

#[derive(Debug, PartialEq, Eq)]
enum Op {
    Add(String, FileUse),
    Remove(String),
}

/// How a file not excluded is found: fuzzy search unless the fuzzy globs
/// leave it out, text search unless its extension is binary or it is a
/// cloud placeholder (`meta`, from the directory listing: never opened).
/// The watcher reports attribute changes, so a file freed up or downloaded
/// again by OneDrive gets its new use.
fn file_use(ex: &Exclusions, path: &Path, meta: Option<&std::fs::Metadata>) -> FileUse {
    FileUse {
        fuzzy: !ex.is_fuzzy_excluded(path),
        search: !is_binary_name(path) && !meta.is_some_and(is_cloud_only),
    }
}

/// What the file list must do for a batch. The disk is checked (metadata
/// only) rather than trusting event kinds, which Windows sometimes reorders.
fn fuzzy_ops(ex: &Exclusions, root: &Path, changes: &[Change]) -> Vec<Op> {
    let mut ops = Vec::new();
    for c in changes {
        let Some(rel) = relative(root, &c.path) else {
            continue;
        };
        match std::fs::symlink_metadata(&c.path) {
            Err(_) => ops.push(Op::Remove(rel)),
            Ok(m) if m.is_dir() => {
                // A folder moved in arrives as one event: walk it. A
                // "modified" folder only means its children changed.
                if c.kind == ChangeKind::Created && !ex.is_excluded(&c.path, true) {
                    let mut sub = FileList::new();
                    walk_into(ex, root, &c.path, &mut sub);
                    sub.for_each_with_use(|p, uses| ops.push(Op::Add(p.to_string(), uses)));
                }
            }
            Ok(m) if m.is_file() => {
                let uses = file_use(ex, &c.path, Some(&m));
                if uses.is_none() || ex.is_excluded(&c.path, false) {
                    ops.push(Op::Remove(rel));
                } else {
                    ops.push(Op::Add(rel, uses));
                }
            }
            Ok(_) => {}
        }
    }
    ops
}

fn build_list(ex: &Exclusions, root: &Path) -> FileList {
    let mut list = FileList::new();
    walk_into(ex, root, root, &mut list);
    list.shrink_to_fit();
    list
}

/// Adds the files under `start` that fuzzy search or text search find to
/// `list` (paths relative to `root`), with a parallel walk. Files are never
/// opened.
fn walk_into(ex: &Exclusions, root: &Path, start: &Path, list: &mut FileList) {
    let shared = Mutex::new(std::mem::take(list));
    let mut builder = ex.walk_builder_from(start);
    builder.threads(
        std::thread::available_parallelism()
            .map_or(2, |n| n.get())
            .min(8),
    );
    builder.build_parallel().run(|| {
        let mut batch = Batch {
            paths: Vec::with_capacity(BATCH),
            list: &shared,
        };
        Box::new(move |entry| {
            let Ok(entry) = entry else {
                return WalkState::Continue;
            };
            if entry.file_type().is_some_and(|t| t.is_file()) {
                let uses = file_use(ex, entry.path(), entry.metadata().ok().as_ref());
                if !uses.is_none()
                    && let Some(rel) = relative(root, entry.path())
                {
                    batch.push(rel, uses);
                }
            }
            WalkState::Continue
        })
    });
    *list = shared.into_inner().unwrap_or_else(PoisonError::into_inner);
}

const BATCH: usize = 256;

/// Per-thread buffer, flushed into the shared list when full and on drop.
struct Batch<'a> {
    paths: Vec<(String, FileUse)>,
    list: &'a Mutex<FileList>,
}

impl Batch<'_> {
    fn push(&mut self, rel: String, uses: FileUse) {
        self.paths.push((rel, uses));
        if self.paths.len() >= BATCH {
            self.flush();
        }
    }

    fn flush(&mut self) {
        let mut list = lock(self.list);
        for (p, uses) in self.paths.drain(..) {
            list.insert_as(&p, uses);
        }
    }
}

impl Drop for Batch<'_> {
    fn drop(&mut self) {
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::mpsc;
    use std::time::Duration;

    fn project(files: &[&str]) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for p in files {
            let p = t.path().join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "").unwrap();
        }
        t
    }

    fn files(t: &tempfile::TempDir) -> ProjectFiles {
        let fuzzy: Vec<String> = crate::DEFAULT_FUZZY_EXCLUDES
            .iter()
            .map(|s| s.to_string())
            .collect();
        ProjectFiles::new(t.path(), &["*.pdb".to_string()], &fuzzy)
    }

    #[test]
    fn nothing_happens_until_used() {
        let t = project(&["a.h"]);
        let f = files(&t);
        assert!(!f.is_watching());
        assert!(!f.is_fuzzy_list_ready());
        f.list_folder(Path::new("")).unwrap();
        assert!(!f.is_watching(), "listing does not start the watcher");
    }

    #[test]
    fn fuzzy_list_keeps_only_searchable_files() {
        let t = project(&[
            "Game.uproject",
            "Source/Game/Game.h",
            "Source/Game/Game.cpp",
            "Content/Hero.uasset",
            "Content/Maps/Main.umap",
            "Content/Data/table.json",
            "Intermediate/Build/x.cpp",
            "Plugins/P/Binaries/Win64/p.dll",
            "Tools/App/obj/x.cs",
            "Tools/App/App.cs",
            "Docs/x.pdb",
        ]);
        let f = files(&t);
        let mut paths = f.with_fuzzy_list(|l| l.paths());
        paths.sort();
        assert_eq!(
            paths,
            vec![
                "Content/Data/table.json",
                "Game.uproject",
                "Source/Game/Game.cpp",
                "Source/Game/Game.h",
                "Tools/App/App.cs",
            ]
        );
        assert!(f.is_fuzzy_list_ready());
        assert!(f.is_watching());
        f.close();
        assert!(!f.is_watching());
        assert!(!f.is_fuzzy_list_ready());
    }

    #[test]
    fn list_folder_rejects_paths_outside_the_project() {
        let t = project(&["Saved/Logs/a.log", "Source/a.h"]);
        let f = files(&t);
        assert!(matches!(
            f.list_folder(Path::new("../x")),
            Err(FilesError::OutsideProject(_))
        ));
        assert!(matches!(
            f.list_folder(Path::new(r"C:\Windows")),
            Err(FilesError::OutsideProject(_))
        ));
        let logs = f.list_folder(Path::new("Saved/Logs")).unwrap();
        assert_eq!(logs.len(), 1);
        assert!(logs[0].excluded, "inside an excluded folder");
        let src = f.list_folder(Path::new("Source")).unwrap();
        assert!(!src[0].excluded);
    }

    #[test]
    fn fuzzy_ops_follow_the_disk() {
        let t = project(&[
            "a.h",
            "b.uasset",
            "Saved/x.h",
            "New/sub/c.h",
            "New/d.uasset",
        ]);
        let ex = files(&t).exclusions();
        let ch = |p: &str, kind| Change {
            path: t.path().join(p),
            kind,
        };
        let ops = fuzzy_ops(
            &ex,
            t.path(),
            &[
                ch("a.h", ChangeKind::Modified),
                ch("b.uasset", ChangeKind::Created),
                ch("gone.h", ChangeKind::Removed),
                ch("Saved", ChangeKind::Created),
                ch("New", ChangeKind::Created),
                ch("New", ChangeKind::Modified),
            ],
        );
        assert_eq!(
            ops,
            vec![
                Op::Add("a.h".into(), FileUse::BOTH),
                Op::Remove("b.uasset".into()),
                Op::Remove("gone.h".into()),
                Op::Add("New/sub/c.h".into(), FileUse::BOTH),
            ]
        );
    }

    #[test]
    fn relative_paths() {
        let root = Path::new(r"C:\P");
        assert_eq!(
            relative(root, Path::new(r"C:\P\a\b.h")).as_deref(),
            Some("a/b.h")
        );
        assert_eq!(relative(root, Path::new(r"C:\P")), None);
        assert_eq!(relative(root, Path::new(r"C:\Q\a")), None);
    }

    /// Waits for an event matching `pred`, skipping others.
    fn wait_for(
        rx: &mpsc::Receiver<WatchEvent>,
        mut pred: impl FnMut(&WatchEvent) -> bool,
    ) -> bool {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(e) if pred(&e) => return true,
                Ok(_) => {}
                Err(_) => return false,
            }
        }
        false
    }

    fn has(e: &WatchEvent, path: &Path, kind: ChangeKind) -> bool {
        matches!(e, WatchEvent::Changes(c) if c.iter().any(|c| c.path == path && c.kind == kind))
    }

    #[test]
    fn watcher_updates_the_fuzzy_list_and_subscribers() {
        let t = project(&["Source/a.h"]);
        let f = files(&t);
        assert_eq!(f.with_fuzzy_list(|l| l.len()), 1);
        let (tx, rx) = mpsc::channel();
        f.subscribe(move |e| {
            let _ = tx.send(e.clone());
        })
        .unwrap();

        let b = t.path().join("Source").join("b.h");
        fs::write(&b, "").unwrap();
        assert!(wait_for(&rx, |e| has(e, &b, ChangeKind::Created)));
        assert!(f.with_fuzzy_list(|l| l.contains("Source/b.h")));

        // Events inside excluded folders never arrive.
        fs::create_dir_all(t.path().join("Intermediate")).unwrap();
        let noise = t.path().join("Intermediate").join("noise.txt");
        fs::write(&noise, "").unwrap();

        // A folder moved in at once is walked.
        let outside = tempfile::tempdir_in(t.path().parent().unwrap()).unwrap();
        fs::create_dir_all(outside.path().join("Moved/Deep")).unwrap();
        fs::write(outside.path().join("Moved/Deep/m.h"), "").unwrap();
        let moved = t.path().join("Moved");
        fs::rename(outside.path().join("Moved"), &moved).unwrap();
        let mut saw_noise = false;
        assert!(wait_for(&rx, |e| {
            saw_noise |=
                matches!(e, WatchEvent::Changes(c) if c.iter().any(|c| c.path.starts_with(&noise)));
            has(e, &moved, ChangeKind::Created)
        }));
        assert!(!saw_noise);
        assert!(f.with_fuzzy_list(|l| l.contains("Moved/Deep/m.h")));

        fs::remove_file(&b).unwrap();
        assert!(wait_for(&rx, |e| has(e, &b, ChangeKind::Removed)));
        assert!(!f.with_fuzzy_list(|l| l.contains("Source/b.h")));

        // Editing an ignore file re-reads it and asks for a rescan.
        fs::write(t.path().join(".gitignore"), "Moved/\n").unwrap();
        assert!(wait_for(&rx, |e| *e == WatchEvent::Rescan));
        assert!(!f.with_fuzzy_list(|l| l.contains("Moved/Deep/m.h")));
        assert!(f.exclusions().is_excluded(Path::new("Moved"), true));
    }

    #[test]
    fn new_exclusions_drop_the_list_and_notify() {
        let t = project(&["a.h", "b.txt"]);
        let f = files(&t);
        assert_eq!(f.with_fuzzy_list(|l| l.len()), 2);
        let (tx, rx) = mpsc::channel();
        let id = f
            .subscribe(move |e| {
                let _ = tx.send(e.clone());
            })
            .unwrap();
        f.set_exclusions(&[], &["*.txt".to_string()]);
        assert_eq!(rx.try_recv().unwrap(), WatchEvent::Rescan);
        assert!(!f.is_fuzzy_list_ready());
        assert_eq!(f.with_fuzzy_list(|l| l.paths()), vec!["a.h"]);
        f.unsubscribe(id);
        f.set_exclusions(&[], &[]);
        assert!(rx.try_recv().is_err());
    }
}

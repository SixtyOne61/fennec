//! Engine headers (option `engine_headers`, ticket 13): the public API of
//! an Unreal engine build, indexed once into a database of its own and then
//! frozen. Go to definition and Ctrl+T consult it after the project.

use crate::indexer::{Found, Index, IndexOptions, IndexStatus, Scope, mtime_ms};
use crate::{IndexError, is_cpp_file, path_hash};
use fennec_files::ProjectFiles;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Folders of the engine that are searched for headers.
const SOURCE_ROOTS: [&str; 2] = ["Engine/Source", "Engine/Plugins"];

/// Folders never entered: private code, bundled libraries and the content
/// and build output next to the sources.
const SKIPPED_DIRS: [&str; 10] = [
    "private",
    "thirdparty",
    "intermediate",
    "binaries",
    "content",
    "shaders",
    "resources",
    "documentation",
    "config",
    "localization",
];

/// Whether the engine file at `rel` (relative to the folder that contains
/// `Engine/`, `/` separated) is part of the public API: under a `Public` or
/// `Classes` folder of `Engine/Source` or `Engine/Plugins`, and not under a
/// skipped folder.
pub(crate) fn is_engine_header(rel: &str) -> bool {
    let lower = rel.to_lowercase();
    if !SOURCE_ROOTS
        .iter()
        .any(|r| lower.starts_with(&format!("{}/", r.to_lowercase())))
    {
        return false;
    }
    let mut dirs: Vec<&str> = lower.split('/').collect();
    dirs.pop(); // the file name
    dirs.iter().any(|d| *d == "public" || *d == "classes")
        && !dirs.iter().any(|d| SKIPPED_DIRS.contains(d))
}

/// The engine folders text search covers when "Include engine" is on: the
/// same ones the headers are indexed from.
pub fn engine_search_tree(root: &Path) -> fennec_files::ExtraTree {
    fennec_files::ExtraTree {
        root: root.to_path_buf(),
        dirs: SOURCE_ROOTS.iter().map(|r| root.join(r)).collect(),
        skip_dir: Arc::new(|name| SKIPPED_DIRS.contains(&name.to_lowercase().as_str())),
        accept: Arc::new(is_engine_header),
    }
}

/// The C++ files of the engine at `root` that [`is_engine_header`] keeps.
/// `stale` is polled now and then: the walk stops when it turns true.
pub(crate) fn scan(root: &Path, stale: &dyn Fn() -> bool) -> Vec<Found> {
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = SOURCE_ROOTS.iter().map(|r| root.join(r)).collect();
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        visited += 1;
        if visited.is_multiple_of(256) && stale() {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if !SKIPPED_DIRS.contains(&name.as_str()) {
                    stack.push(path);
                }
            } else if kind.is_file() && is_cpp_file(&path) {
                let Some(rel) = relative(root, &path) else {
                    continue;
                };
                if !is_engine_header(&rel) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                out.push(Found {
                    rel,
                    abs: path,
                    mtime: mtime_ms(&meta),
                    size: meta.len() as i64,
                });
            }
        }
    }
    out
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    Some(rel.to_string_lossy().replace('\\', "/"))
}

/// Identity of an engine build: what `Engine/Build/Build.version` says
/// (version, changelist, branch), or nothing when it cannot be read.
fn build_identity(root: &Path) -> String {
    std::fs::read_to_string(root.join("Engine/Build/Build.version"))
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}

/// Where the headers of the engine at `root` are indexed: one database per
/// engine folder and build, `engine-<hash of the folder>-<hash of the
/// build>.db` next to the project indexes.
pub fn engine_database(root: &Path) -> Option<PathBuf> {
    let dir = directories::BaseDirs::new()?
        .data_local_dir()
        .join("Fennec")
        .join("index");
    Some(dir.join(engine_database_name(root)))
}

pub(crate) fn engine_database_name(root: &Path) -> String {
    let build = build_identity(root);
    format!(
        "engine-{}-{}.db",
        path_hash(root),
        path_hash(Path::new(&build))
    )
}

/// Deletes the databases of other builds of the engine at `root`, which a
/// build change leaves behind. `dir` is the folder of `engine_database`.
pub fn forget_other_builds(root: &Path, dir: &Path) {
    let prefix = format!("engine-{}-", path_hash(root));
    let keep = engine_database_name(root);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let stem = name
            .strip_suffix("-wal")
            .or_else(|| name.strip_suffix("-shm"))
            .unwrap_or(&name);
        if name.starts_with(&prefix) && stem != keep {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

impl Index {
    /// Indexes the public headers of the engine at `root` (the folder that
    /// contains `Engine/`) into `db_path`, in the background. The database
    /// is complete after the first run and not looked at again.
    pub fn open_engine(
        root: &Path,
        db_path: &Path,
        options: IndexOptions,
        on_status: impl Fn(&IndexStatus) + Send + Sync + 'static,
    ) -> Result<Self, IndexError> {
        let files = Arc::new(ProjectFiles::new(root, &[], &[]));
        Self::open_scoped(files, db_path, options, Scope::Engine, on_status)
    }

    /// The folder that contains `Engine/`, for an index made by
    /// [`Index::open_engine`].
    pub fn root(&self) -> &Path {
        &self.inner.root
    }

    /// Makes `engine` (or nothing) the headers consulted after this
    /// project's own symbols.
    pub fn set_engine(&self, engine: Option<Arc<Index>>) {
        if let Some(e) = &engine {
            e.set_paused(self.inner.paused.load(std::sync::atomic::Ordering::SeqCst));
        }
        *self
            .inner
            .engine
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = engine;
    }

    /// The engine headers attached with [`Index::set_engine`].
    pub fn engine(&self) -> Option<Arc<Index>> {
        self.inner
            .engine
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;

//! Which paths the tree dims and every search leaves out.

use ignore::WalkBuilder;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// Folder names excluded at any depth (compared case-insensitively):
/// Unreal and .NET build output, IDE and VCS folders.
pub const DEFAULT_EXCLUDED_DIRS: &[&str] = &[
    "Binaries",
    "Intermediate",
    "DerivedDataCache",
    "Saved",
    ".vs",
    "bin",
    "obj",
    ".git",
    ".hg",
    ".svn",
];

/// Ignore files honored in every folder of the project and its parents.
/// `.p4ignore` is read as a custom ignore file (the `P4IGNORE` variable and
/// P4 config are not read).
pub const IGNORE_FILES: &[&str] = &[".p4ignore", ".ignore", ".gitignore"];

/// Default fuzzy-only excludes (settings `files.fuzzy_exclude`).
pub const DEFAULT_FUZZY_EXCLUDES: &[&str] = &["*.uasset", "*.umap"];

/// Answers "is this path excluded" for the tree, the fuzzy file list and
/// text search, and builds the matching `ignore` walker.
///
/// Precedence follows the `ignore` crate, so the tree (which checks paths
/// one by one) and the walkers agree: default folders and user globs first,
/// then `.p4ignore` over `.ignore` over `.gitignore`, the deepest folder
/// deciding within each kind.
pub struct Exclusions {
    root: PathBuf,
    rules: Arc<Rules>,
    fuzzy: Gitignore,
    /// Ignore files per folder, loaded on first use. Only folders the tree
    /// or the watcher touched are cached.
    cache: Mutex<HashMap<PathBuf, Arc<FolderIgnores>>>,
}

impl std::fmt::Debug for Exclusions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Exclusions")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

/// Rules that need no file: shared with the walker's entry filter.
struct Rules {
    user: Gitignore,
}

impl Rules {
    fn matches(&self, path: &Path, is_dir: bool) -> bool {
        (is_dir && is_default_dir(path)) || self.user.matched(path, is_dir).is_ignore()
    }
}

fn is_default_dir(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        DEFAULT_EXCLUDED_DIRS
            .iter()
            .any(|d| d.eq_ignore_ascii_case(n))
    })
}

/// The ignore files of one folder, in [`IGNORE_FILES`] order.
#[derive(Default)]
struct FolderIgnores([Option<Gitignore>; 3]);

/// Beyond this many cached folders the cache starts over.
const MAX_CACHED_FOLDERS: usize = 20_000;

fn globs(root: &Path, lines: &[String], what: &str) -> Gitignore {
    let mut b = GitignoreBuilder::new(root);
    // Windows file names are case-insensitive.
    let _ = b.case_insensitive(cfg!(windows));
    for line in lines {
        if let Err(e) = b.add_line(None, line) {
            log::warn!("ignoring invalid {what} glob {line:?}: {e}");
        }
    }
    b.build().unwrap_or_else(|e| {
        log::warn!("invalid {what} globs: {e}");
        Gitignore::empty()
    })
}

fn load_ignores(dir: &Path) -> FolderIgnores {
    let mut out = FolderIgnores::default();
    for (slot, name) in out.0.iter_mut().zip(IGNORE_FILES) {
        let path = dir.join(name);
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() || crate::cloud::is_cloud_only(&meta) {
            continue;
        }
        let mut b = GitignoreBuilder::new(dir);
        if let Some(e) = b.add(&path) {
            log::warn!("{}: {e}", path.display());
        }
        if let Ok(g) = b.build()
            && !g.is_empty()
        {
            *slot = Some(g);
        }
    }
    out
}

impl Exclusions {
    /// `exclude`: user globs applied everywhere; `fuzzy_exclude`: globs
    /// applied to the fuzzy file list only. Both use `.gitignore` syntax
    /// relative to `root` (`*.pdb`, `Content/Movies/`, `!keep.txt`).
    /// Invalid globs are logged and skipped. No I/O.
    pub fn new(root: &Path, exclude: &[String], fuzzy_exclude: &[String]) -> Self {
        Self {
            root: root.to_path_buf(),
            rules: Arc::new(Rules {
                user: globs(root, exclude, "exclude"),
            }),
            fuzzy: globs(root, fuzzy_exclude, "fuzzy exclude"),
            cache: Mutex::default(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `path` made absolute, and its components below the root; `None`
    /// outside the root or with `..`.
    fn split<'a>(&self, path: &'a Path) -> Option<(PathBuf, Vec<&'a OsStr>)> {
        let rel = if path.is_absolute() {
            path.strip_prefix(&self.root).ok()?
        } else {
            path
        };
        let mut comps = Vec::new();
        for c in rel.components() {
            match c {
                Component::Normal(n) => comps.push(n),
                Component::CurDir => {}
                _ => return None,
            }
        }
        Some((self.root.join(rel), comps))
    }

    /// Whether `path` (absolute, or relative to the root) is excluded,
    /// itself or through one of its folders. Paths outside the root are not.
    pub fn is_excluded(&self, path: &Path, is_dir: bool) -> bool {
        let Some((_, comps)) = self.split(path) else {
            return false;
        };
        let mut cur = self.root.clone();
        for (i, c) in comps.iter().enumerate() {
            cur.push(c);
            if self.entry_excluded(&cur, i + 1 < comps.len() || is_dir) {
                return true;
            }
        }
        false
    }

    /// Like [`Exclusions::is_excluded`] but checks only the last component,
    /// for listing a folder whose own state is already known.
    pub fn is_entry_excluded(&self, path: &Path, is_dir: bool) -> bool {
        match self.split(path) {
            Some((abs, comps)) if !comps.is_empty() => self.entry_excluded(&abs, is_dir),
            _ => false,
        }
    }

    fn entry_excluded(&self, abs: &Path, is_dir: bool) -> bool {
        self.rules.matches(abs, is_dir) || self.ignored_by_files(abs, is_dir)
    }

    fn ignored_by_files(&self, abs: &Path, is_dir: bool) -> bool {
        let Some(parent) = abs.parent() else {
            return false;
        };
        // Deepest folder first, up to the drive (like `WalkBuilder::parents`).
        let chain: Vec<Arc<FolderIgnores>> = {
            let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            if cache.len() > MAX_CACHED_FOLDERS {
                cache.clear();
            }
            parent
                .ancestors()
                .map(|d| {
                    cache
                        .entry(d.to_path_buf())
                        .or_insert_with(|| Arc::new(load_ignores(d)))
                        .clone()
                })
                .collect()
        };
        for kind in 0..IGNORE_FILES.len() {
            for folder in &chain {
                if let Some(g) = &folder.0[kind] {
                    let m = g.matched(abs, is_dir);
                    if !m.is_none() {
                        return m.is_ignore();
                    }
                }
            }
        }
        false
    }

    /// Whether a file is left out of the fuzzy file list by the fuzzy globs
    /// (on top of [`Exclusions::is_excluded`]).
    pub fn is_fuzzy_excluded(&self, path: &Path) -> bool {
        let Some((abs, comps)) = self.split(path) else {
            return false;
        };
        let rel = abs.strip_prefix(&self.root).unwrap_or(&abs);
        !comps.is_empty()
            && self
                .fuzzy
                .matched_path_or_any_parents(rel, false)
                .is_ignore()
    }

    /// A walker over the root that skips everything excluded (ignore files,
    /// defaults, user globs). Hidden files are kept; links are not followed.
    /// Text search adds its own filters and runs it in parallel.
    pub fn walk_builder(&self) -> WalkBuilder {
        self.builder(&self.root, false)
    }

    /// A walker over `dirs` (folders under the root) with the same
    /// exclusions as [`Exclusions::walk_builder`], that also skips the
    /// folders whose name `skip_dir` accepts. The `dirs` themselves are
    /// always entered: the caller leaves out the excluded ones. `None` when
    /// `dirs` is empty.
    pub fn walk_builder_in(
        &self,
        dirs: &[PathBuf],
        skip_dir: impl Fn(&str) -> bool + Send + Sync + 'static,
    ) -> Option<WalkBuilder> {
        let (first, rest) = dirs.split_first()?;
        let mut b = self.builder(first, false);
        for d in rest {
            b.add(d);
        }
        let rules = self.rules.clone();
        b.filter_entry(move |e| {
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            !rules.matches(e.path(), is_dir)
                && !(is_dir && e.file_name().to_str().is_some_and(&skip_dir))
        });
        Some(b)
    }

    /// The walker for the fuzzy list, from `start` (the root or a folder
    /// under it, assumed not excluded): also skips folders the fuzzy globs
    /// exclude (files are checked by the caller).
    pub(crate) fn fuzzy_walk_builder(&self, start: &Path) -> WalkBuilder {
        self.builder(start, true)
    }

    fn builder(&self, start: &Path, fuzzy: bool) -> WalkBuilder {
        let mut b = WalkBuilder::new(start);
        b.standard_filters(false)
            .hidden(false)
            .parents(true)
            .ignore(true)
            .git_ignore(true)
            .require_git(false)
            .follow_links(false)
            .add_custom_ignore_filename(IGNORE_FILES[0]);
        let rules = self.rules.clone();
        let fuzzy = fuzzy.then(|| (self.root.clone(), self.fuzzy.clone()));
        b.filter_entry(move |e| {
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            if rules.matches(e.path(), is_dir) {
                return false;
            }
            match &fuzzy {
                Some((root, g)) if is_dir => e
                    .path()
                    .strip_prefix(root)
                    .map_or(true, |rel| !g.matched(rel, true).is_ignore()),
                _ => true,
            }
        });
        b
    }

    /// Forgets the cached ignore files of `dir` (after one of them changed).
    pub fn invalidate(&self, dir: &Path) {
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for (p, content) in files {
            let p = t.path().join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, content).unwrap();
        }
        t
    }

    fn ex(t: &tempfile::TempDir, exclude: &[&str]) -> Exclusions {
        let exclude: Vec<String> = exclude.iter().map(|s| s.to_string()).collect();
        let fuzzy: Vec<String> = DEFAULT_FUZZY_EXCLUDES
            .iter()
            .map(|s| s.to_string())
            .collect();
        Exclusions::new(t.path(), &exclude, &fuzzy)
    }

    fn dir(e: &Exclusions, p: &str) -> bool {
        e.is_excluded(Path::new(p), true)
    }

    fn file(e: &Exclusions, p: &str) -> bool {
        e.is_excluded(Path::new(p), false)
    }

    #[test]
    fn default_folders_at_any_depth_and_any_case() {
        let t = project(&[]);
        let e = ex(&t, &[]);
        for d in [
            "Binaries",
            "Intermediate",
            "DerivedDataCache",
            "Saved",
            ".vs",
            "Plugins/Foo/Binaries",
            "Plugins/Foo/intermediate",
            "Tools/App/bin",
            "Tools/App/obj",
            ".git",
        ] {
            assert!(dir(&e, d), "{d}");
        }
        assert!(file(&e, "Saved/Logs/Game.log"));
        assert!(file(&e, "Plugins/Foo/Binaries/Win64/x.dll"));
        assert!(!dir(&e, "Source"));
        assert!(!dir(&e, "Content"));
        assert!(!file(&e, "Source/Game/Game.h"));
        // Only folders: a file named `bin` stays.
        assert!(!file(&e, "Tools/bin"));
        assert!(!dir(&e, "Binaries2"));
    }

    #[test]
    fn absolute_paths_and_paths_outside_the_root() {
        let t = project(&[]);
        let e = ex(&t, &[]);
        assert!(e.is_excluded(&t.path().join("Saved").join("x.txt"), false));
        assert!(!e.is_excluded(&t.path().join("Source").join("x.h"), false));
        assert!(!e.is_excluded(Path::new(r"Z:\elsewhere\Saved\x.txt"), false));
        assert!(!e.is_excluded(Path::new(""), true));
    }

    #[test]
    fn user_globs() {
        let t = project(&[]);
        let e = ex(&t, &["*.pdb", "Content/Movies/", "/Docs", "!keep.pdb"]);
        assert!(file(&e, "Source/x.pdb"));
        assert!(file(&e, "a/b/c/x.PDB"), "case-insensitive on Windows");
        assert!(!file(&e, "keep.pdb"));
        assert!(dir(&e, "Content/Movies"));
        assert!(file(&e, "Content/Movies/intro.mp4"));
        assert!(!dir(&e, "Content/Maps"));
        assert!(dir(&e, "Docs"));
        assert!(!dir(&e, "Source/Docs"), "anchored to the root");
    }

    #[test]
    fn invalid_user_globs_are_skipped() {
        let t = project(&[]);
        let e = ex(&t, &["{unclosed", "*.tmp"]);
        assert!(file(&e, "x.tmp"));
        assert!(!file(&e, "x.h"));
    }

    #[test]
    fn gitignore_nested_and_whitelist() {
        let t = project(&[
            (".gitignore", "*.log\nbuild/\n"),
            ("Source/.gitignore", "!keep.log\ngenerated/\n"),
        ]);
        let e = ex(&t, &[]);
        assert!(file(&e, "x.log"));
        assert!(file(&e, "Source/x.log"));
        assert!(!file(&e, "Source/keep.log"), "deeper whitelist wins");
        assert!(dir(&e, "build"));
        assert!(file(&e, "build/out.txt"));
        assert!(dir(&e, "Source/generated"));
        assert!(!dir(&e, "generated"), "nested rules stay in their folder");
        assert!(!file(&e, "Source/main.cpp"));
    }

    #[test]
    fn ignore_and_p4ignore() {
        let t = project(&[
            (".gitignore", "*.txt\n"),
            (".ignore", "!notes.txt\n"),
            (".p4ignore", "*.bak\n"),
            ("Sub/.p4ignore", "local/\n"),
        ]);
        let e = ex(&t, &[]);
        assert!(file(&e, "a.txt"));
        assert!(
            !file(&e, "notes.txt"),
            ".ignore takes precedence over .gitignore"
        );
        assert!(file(&e, "x.bak"));
        assert!(dir(&e, "Sub/local"));
        assert!(!dir(&e, "local"));
    }

    #[test]
    fn invalidate_rereads_ignore_files() {
        let t = project(&[(".gitignore", "*.a\n")]);
        let e = ex(&t, &[]);
        assert!(file(&e, "x.a"));
        fs::write(t.path().join(".gitignore"), "*.b\n").unwrap();
        assert!(file(&e, "x.a"), "cached until invalidated");
        e.invalidate(t.path());
        assert!(!file(&e, "x.a"));
        assert!(file(&e, "x.b"));
    }

    #[test]
    fn entry_check_ignores_the_parents() {
        let t = project(&[]);
        let e = ex(&t, &[]);
        assert!(!e.is_entry_excluded(Path::new("Saved/Logs"), true));
        assert!(e.is_entry_excluded(Path::new("Saved"), true));
    }

    #[test]
    fn fuzzy_globs_apply_to_the_fuzzy_list_only() {
        let t = project(&[]);
        let e = ex(&t, &[]);
        assert!(e.is_fuzzy_excluded(Path::new("Content/Maps/Main.umap")));
        assert!(e.is_fuzzy_excluded(&t.path().join("Content/Hero.uasset")));
        assert!(!e.is_fuzzy_excluded(Path::new("Source/Hero.h")));
        assert!(!file(&e, "Content/Hero.uasset"));

        let custom = Exclusions::new(t.path(), &[], &["Content/".to_string()]);
        assert!(custom.is_fuzzy_excluded(Path::new("Content/Sub/x.json")));
        assert!(!custom.is_fuzzy_excluded(Path::new("Content.txt")));
        assert!(!custom.is_fuzzy_excluded(Path::new("Z:/other/Content/x")));
    }

    #[test]
    fn walker_agrees_with_is_excluded() {
        let files = [
            (".gitignore", "*.log\n"),
            (".p4ignore", "Local/\n"),
            ("Source/Game.h", ""),
            ("Source/.ignore", "gen.h\n"),
            ("Source/gen.h", ""),
            ("Source/x.log", ""),
            ("Saved/Logs/a.txt", ""),
            ("Local/a.h", ""),
            ("Tools/App/bin/Debug/app.dll", ""),
            ("Tools/App/App.cs", ""),
            ("Docs/x.pdb", ""),
            ("Content/Hero.uasset", ""),
        ];
        let t = project(&files);
        let e = ex(&t, &["*.pdb"]);
        let mut walked: Vec<String> = e
            .walk_builder()
            .build()
            .filter_map(Result::ok)
            .filter(|d| d.file_type().is_some_and(|t| t.is_file()))
            .map(|d| rel(t.path(), d.path()))
            .collect();
        walked.sort();
        let mut expected: Vec<String> = files
            .iter()
            .map(|(p, _)| p.to_string())
            .filter(|p| !file(&e, p))
            .collect();
        expected.sort();
        assert_eq!(walked, expected);
        assert_eq!(
            walked,
            vec![
                ".gitignore",
                ".p4ignore",
                "Content/Hero.uasset",
                "Source/.ignore",
                "Source/Game.h",
                "Tools/App/App.cs",
            ]
        );
    }

    #[test]
    fn a_walk_of_some_folders_keeps_the_exclusions_and_skips_named_folders() {
        let t = project(&[
            (".gitignore", "*.gen.h\n"),
            ("Source/A.h", ""),
            ("Source/A.gen.h", ""),
            ("Source/Old/B.h", ""),
            ("Plugins/X/Source/C.h", ""),
            ("Plugins/X/Content/D.h", ""),
            ("Plugins/X/Binaries/E.h", ""),
            ("Content/F.h", ""),
            ("Root.h", ""),
        ]);
        let e = ex(&t, &["Source/Old/"]);
        let dirs = [t.path().join("Source"), t.path().join("Plugins")];
        let mut walked: Vec<String> = e
            .walk_builder_in(&dirs, |n| n.eq_ignore_ascii_case("content"))
            .expect("walker")
            .build()
            .filter_map(Result::ok)
            .filter(|d| d.file_type().is_some_and(|t| t.is_file()))
            .map(|d| rel(t.path(), d.path()))
            .collect();
        walked.sort();
        assert_eq!(walked, vec!["Plugins/X/Source/C.h", "Source/A.h"]);
        assert!(e.walk_builder_in(&[], |_| false).is_none());
    }

    fn rel(root: &Path, p: &Path) -> String {
        p.strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/")
    }
}

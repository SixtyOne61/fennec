//! Compact list of the project files fuzzy search and text search can find.

/// What a file of a [`FileList`] is found by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileUse {
    /// Listed by fuzzy search (Ctrl+P): not left out by `files.fuzzy_exclude`.
    pub fuzzy: bool,
    /// Read by text search: no binary extension.
    pub search: bool,
}

impl FileUse {
    pub const BOTH: Self = Self {
        fuzzy: true,
        search: true,
    };

    pub fn is_none(self) -> bool {
        !self.fuzzy && !self.search
    }

    fn bits(self) -> u8 {
        (u8::from(self.fuzzy) * FUZZY) | (u8::from(self.search) * SEARCH)
    }

    fn from_bits(bits: u8) -> Self {
        Self {
            fuzzy: bits & FUZZY != 0,
            search: bits & SEARCH != 0,
        }
    }
}

const FUZZY: u8 = 1;
const SEARCH: u8 = 2;

/// Relative paths (`/`-separated) stored as a tree: each folder name is kept
/// once and files only store their own name in their folder, so there is no
/// string per full path. Each file has a [`FileUse`] (one byte), so one walk
/// and one list serve fuzzy search and text search. Paths are
/// case-sensitive, as reported by the OS. `\` is accepted as a separator on
/// input.
///
/// [`FileList::len`], [`FileList::contains`], [`FileList::for_each`] and
/// [`FileList::paths`] see the fuzzy files only.
#[derive(Debug, Clone)]
pub struct FileList {
    /// Folder nodes; `ROOT` is the project root. Freed slots are reused.
    nodes: Vec<Folder>,
    free: Vec<u32>,
    /// Fuzzy files.
    len: usize,
    /// Files text search reads.
    searchable: usize,
}

#[derive(Debug, Clone, Default)]
struct Folder {
    parent: u32,
    name: Box<str>,
    /// Sub-folder ids, sorted by name.
    folders: Vec<u32>,
    /// File names, sorted.
    files: Vec<Box<str>>,
    /// [`FileUse`] bits of each file, in `files` order.
    uses: Vec<u8>,
}

const ROOT: u32 = 0;

fn components(rel: &str) -> Vec<&str> {
    rel.split(['/', '\\'])
        .filter(|c| !c.is_empty() && *c != ".")
        .collect()
}

impl Default for FileList {
    fn default() -> Self {
        Self::new()
    }
}

impl FileList {
    pub fn new() -> Self {
        Self {
            nodes: vec![Folder::default()],
            free: Vec::new(),
            len: 0,
            searchable: 0,
        }
    }

    /// Number of fuzzy files.
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Number of files text search reads.
    pub fn searchable_len(&self) -> usize {
        self.searchable
    }

    /// Adds a file found by both searches; `false` if it was already there
    /// or the path is empty.
    pub fn insert(&mut self, rel: &str) -> bool {
        self.insert_as(rel, FileUse::BOTH)
    }

    /// Adds a file, or changes the [`FileUse`] of one already there; `true`
    /// only when added. A file found by neither search is not added.
    pub fn insert_as(&mut self, rel: &str, uses: FileUse) -> bool {
        if rel.ends_with(['/', '\\']) || uses.is_none() {
            return false;
        }
        let comps = components(rel);
        let Some((file, folders)) = comps.split_last() else {
            return false;
        };
        let mut cur = ROOT;
        for name in folders {
            cur = match self.find_folder(cur, name) {
                Ok(i) => self.nodes[cur as usize].folders[i],
                Err(i) => {
                    let id = self.alloc(cur, name);
                    self.nodes[cur as usize].folders.insert(i, id);
                    id
                }
            };
        }
        let bits = uses.bits();
        let node = &mut self.nodes[cur as usize];
        match node.files.binary_search_by(|f| (**f).cmp(file)) {
            Ok(i) => {
                let old = std::mem::replace(&mut node.uses[i], bits);
                self.count(old, false);
                self.count(bits, true);
                false
            }
            Err(i) => {
                node.files.insert(i, (*file).into());
                node.uses.insert(i, bits);
                self.count(bits, true);
                true
            }
        }
    }

    /// Updates the counters for a file with `bits` added or removed.
    fn count(&mut self, bits: u8, add: bool) {
        for (flag, n) in [(FUZZY, &mut self.len), (SEARCH, &mut self.searchable)] {
            if bits & flag != 0 {
                if add {
                    *n += 1;
                } else {
                    *n -= 1;
                }
            }
        }
    }

    /// Removes a file, or a folder and everything under it (the file first
    /// when both exist). `false` if nothing matched.
    pub fn remove(&mut self, rel: &str) -> bool {
        let comps = components(rel);
        let Some((last, folders)) = comps.split_last() else {
            return false;
        };
        let Some(cur) = self.folder(folders) else {
            return false;
        };
        let node = &mut self.nodes[cur as usize];
        if let Ok(i) = node.files.binary_search_by(|f| (**f).cmp(last)) {
            node.files.remove(i);
            let bits = node.uses.remove(i);
            self.count(bits, false);
        } else if let Ok(i) = self.find_folder(cur, last) {
            let id = self.nodes[cur as usize].folders.remove(i);
            self.free_subtree(id);
        } else {
            return false;
        }
        self.prune(cur);
        true
    }

    /// Whether `rel` is a fuzzy file.
    pub fn contains(&self, rel: &str) -> bool {
        self.uses(rel).is_some_and(|u| u.fuzzy)
    }

    /// How a file is found; `None` when it is not in the list.
    pub fn uses(&self, rel: &str) -> Option<FileUse> {
        let comps = components(rel);
        let (file, folders) = comps.split_last()?;
        let node = &self.nodes[self.folder(folders)? as usize];
        let i = node.files.binary_search_by(|f| (**f).cmp(file)).ok()?;
        Some(FileUse::from_bits(node.uses[i]))
    }

    /// Calls `f` with the relative path of every fuzzy file, folders first
    /// in name order. The `&str` is only valid for the call (one buffer
    /// reused).
    pub fn for_each(&self, mut f: impl FnMut(&str)) {
        let mut buf = String::new();
        self.visit(ROOT, FUZZY, &mut buf, &mut |p, _| f(p));
    }

    /// Calls `f` with every file and its use, in the same order.
    pub fn for_each_with_use(&self, mut f: impl FnMut(&str, FileUse)) {
        let mut buf = String::new();
        self.visit(ROOT, FUZZY | SEARCH, &mut buf, &mut |p, bits| {
            f(p, FileUse::from_bits(bits))
        });
    }

    /// Appends to `out` the next files text search reads, at most `max`, in
    /// the order of [`FileList::for_each`]: from the start, or after the path
    /// `after` (which need not be in the list any more). A search goes
    /// through the list a batch at a time this way, without holding it.
    pub fn searchable_after(&self, after: Option<&str>, max: usize, out: &mut Vec<String>) {
        let rest = after.map(components).unwrap_or_default();
        let limit = out.len().saturating_add(max);
        let mut buf = String::new();
        self.collect_after(ROOT, &rest, &mut buf, limit, out);
    }

    /// The searchable files under `id` that come after `rest` (a path
    /// relative to `id`; empty: all of them), until `out` holds `limit`.
    fn collect_after(
        &self,
        id: u32,
        rest: &[&str],
        buf: &mut String,
        limit: usize,
        out: &mut Vec<String>,
    ) {
        let node = &self.nodes[id as usize];
        let base = buf.len();
        let (first_folder, first_file) = match rest {
            [] => (0, 0),
            // A file: every folder comes before it.
            [file] => (
                node.folders.len(),
                match node.files.binary_search_by(|f| (**f).cmp(file)) {
                    Ok(i) => i + 1,
                    Err(i) => i,
                },
            ),
            [dir, tail @ ..] => match self.find_folder(id, dir) {
                Ok(i) => {
                    let child = node.folders[i];
                    buf.push_str(&self.nodes[child as usize].name);
                    buf.push('/');
                    self.collect_after(child, tail, buf, limit, out);
                    buf.truncate(base);
                    (i + 1, 0)
                }
                Err(i) => (i, 0),
            },
        };
        for &child in &node.folders[first_folder..] {
            if out.len() >= limit {
                return;
            }
            buf.push_str(&self.nodes[child as usize].name);
            buf.push('/');
            self.collect_after(child, &[], buf, limit, out);
            buf.truncate(base);
        }
        for (file, &bits) in node.files.iter().zip(&node.uses).skip(first_file) {
            if out.len() >= limit {
                return;
            }
            if bits & SEARCH != 0 {
                buf.push_str(file);
                out.push(buf.clone());
                buf.truncate(base);
            }
        }
    }

    /// Releases spare capacity, e.g. after the initial walk.
    pub fn shrink_to_fit(&mut self) {
        for n in &mut self.nodes {
            n.folders.shrink_to_fit();
            n.files.shrink_to_fit();
            n.uses.shrink_to_fit();
        }
        self.nodes.shrink_to_fit();
        self.free.shrink_to_fit();
    }

    /// Visits the files that have `flag`.
    fn visit(&self, id: u32, flag: u8, buf: &mut String, f: &mut impl FnMut(&str, u8)) {
        let node = &self.nodes[id as usize];
        let base = buf.len();
        for &child in &node.folders {
            buf.push_str(&self.nodes[child as usize].name);
            buf.push('/');
            self.visit(child, flag, buf, f);
            buf.truncate(base);
        }
        for (file, &bits) in node.files.iter().zip(&node.uses) {
            if bits & flag != 0 {
                buf.push_str(file);
                f(buf, bits);
                buf.truncate(base);
            }
        }
    }

    fn find_folder(&self, parent: u32, name: &str) -> Result<usize, usize> {
        self.nodes[parent as usize]
            .folders
            .binary_search_by(|&id| (*self.nodes[id as usize].name).cmp(name))
    }

    fn folder(&self, names: &[&str]) -> Option<u32> {
        let mut cur = ROOT;
        for name in names {
            let i = self.find_folder(cur, name).ok()?;
            cur = self.nodes[cur as usize].folders[i];
        }
        Some(cur)
    }

    fn alloc(&mut self, parent: u32, name: &str) -> u32 {
        let node = Folder {
            parent,
            name: name.into(),
            ..Folder::default()
        };
        if let Some(id) = self.free.pop() {
            self.nodes[id as usize] = node;
            id
        } else {
            self.nodes.push(node);
            u32::try_from(self.nodes.len() - 1).expect("too many folders")
        }
    }

    fn free_subtree(&mut self, id: u32) {
        let mut stack = vec![id];
        while let Some(id) = stack.pop() {
            let node = std::mem::take(&mut self.nodes[id as usize]);
            for bits in node.uses {
                self.count(bits, false);
            }
            stack.extend(node.folders);
            self.free.push(id);
        }
    }

    /// Frees `id` and its parents while they hold nothing.
    fn prune(&mut self, mut id: u32) {
        while id != ROOT {
            let node = &self.nodes[id as usize];
            if !node.files.is_empty() || !node.folders.is_empty() {
                return;
            }
            let parent = node.parent;
            let siblings = &mut self.nodes[parent as usize].folders;
            siblings.retain(|&c| c != id);
            self.nodes[id as usize] = Folder::default();
            self.free.push(id);
            id = parent;
        }
    }

    /// All fuzzy paths, allocated. Prefer [`FileList::for_each`].
    pub fn paths(&self) -> Vec<String> {
        let mut v = Vec::with_capacity(self.len());
        self.for_each(|p| v.push(p.to_string()));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(paths: &[&str]) -> FileList {
        let mut l = FileList::new();
        for p in paths {
            l.insert(p);
        }
        l
    }

    #[test]
    fn insert_and_iterate_in_tree_order() {
        let l = list(&[
            "Source/Game/Game.cpp",
            "README.md",
            "Source/Game/Game.h",
            "Source/Game.Target.cs",
            "Config/DefaultGame.ini",
        ]);
        assert_eq!(l.len(), 5);
        assert_eq!(
            l.paths(),
            vec![
                "Config/DefaultGame.ini",
                "Source/Game/Game.cpp",
                "Source/Game/Game.h",
                "Source/Game.Target.cs",
                "README.md",
            ]
        );
    }

    #[test]
    fn duplicates_and_empty_paths_are_ignored() {
        let mut l = FileList::new();
        assert!(l.insert("a/b.h"));
        assert!(!l.insert("a/b.h"));
        assert!(!l.insert(""));
        assert!(!l.insert("a//"));
        assert_eq!(l.len(), 1);
        assert!(l.contains("a/b.h"));
        assert!(!l.contains("a"));
        assert!(!l.contains("a/b"));
    }

    #[test]
    fn remove_file_prunes_empty_folders() {
        let mut l = list(&["a/b/c.h", "a/d.h"]);
        assert!(l.remove("a/b/c.h"));
        assert!(!l.remove("a/b/c.h"));
        assert_eq!(l.paths(), vec!["a/d.h"]);
        assert!(l.remove("a/d.h"));
        assert!(l.is_empty());
        assert_eq!(l.paths(), Vec::<String>::new());
        // Folder slots are reused.
        assert!(l.insert("x/y/z.h"));
        assert_eq!(l.paths(), vec!["x/y/z.h"]);
    }

    #[test]
    fn remove_folder_removes_its_subtree() {
        let mut l = list(&["a/b/c.h", "a/b/d/e.h", "a/f.h", "ab/g.h"]);
        assert!(l.remove("a/b"));
        assert_eq!(l.len(), 2);
        assert_eq!(l.paths(), vec!["a/f.h", "ab/g.h"]);
        assert!(!l.remove("missing/folder"));
        assert!(l.remove("a"));
        assert_eq!(l.paths(), vec!["ab/g.h"]);
    }

    #[test]
    fn a_file_and_a_folder_may_share_a_name() {
        let mut l = list(&["a/x", "a/x/y.h"]);
        assert_eq!(l.len(), 2);
        // A path names the file first; the folder goes on the next call.
        assert!(l.remove("a/x"));
        assert_eq!(l.paths(), vec!["a/x/y.h"]);
        assert!(l.remove("a/x"));
        assert!(l.is_empty());
    }

    const FUZZY_ONLY: FileUse = FileUse {
        fuzzy: true,
        search: false,
    };
    const SEARCH_ONLY: FileUse = FileUse {
        fuzzy: false,
        search: true,
    };

    fn searchable(l: &FileList, after: Option<&str>, max: usize) -> Vec<String> {
        let mut out = Vec::new();
        l.searchable_after(after, max, &mut out);
        out
    }

    #[test]
    fn each_file_says_which_search_finds_it() {
        let mut l = FileList::new();
        assert!(l.insert("Source/A.h"));
        assert!(l.insert_as("Content/Icon.png", FUZZY_ONLY));
        assert!(l.insert_as("Content/Data/table.json", SEARCH_ONLY));
        assert!(!l.insert_as(
            "Content/Hero.uasset",
            FileUse {
                fuzzy: false,
                search: false
            }
        ));
        assert_eq!((l.len(), l.searchable_len()), (2, 2));
        assert_eq!(l.paths(), vec!["Content/Icon.png", "Source/A.h"]);
        assert!(!l.contains("Content/Data/table.json"));
        assert_eq!(l.uses("Content/Data/table.json"), Some(SEARCH_ONLY));
        assert_eq!(l.uses("Content/Hero.uasset"), None);
        assert_eq!(
            searchable(&l, None, 10),
            vec!["Content/Data/table.json", "Source/A.h"]
        );

        // Changing the use of a file keeps one entry.
        assert!(!l.insert_as("Source/A.h", SEARCH_ONLY));
        assert_eq!((l.len(), l.searchable_len()), (1, 2));
        assert!(!l.insert_as("Source/A.h", FileUse::BOTH));
        assert_eq!((l.len(), l.searchable_len()), (2, 2));

        assert!(l.remove("Content"));
        assert_eq!((l.len(), l.searchable_len()), (1, 1));
        assert!(l.remove("Source/A.h"));
        assert_eq!((l.len(), l.searchable_len()), (0, 0));
    }

    #[test]
    fn searchable_files_come_in_batches_after_a_cursor() {
        let mut l = list(&["a/b/c.h", "a/b/d.h", "a/e.h", "f.h", "z/y.h"]);
        l.insert_as("a/b/skip.png", FUZZY_ONLY);
        let mut all = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let batch = searchable(&l, cursor.as_deref(), 2);
            let Some(last) = batch.last().cloned() else {
                break;
            };
            assert!(batch.len() <= 2);
            all.extend(batch);
            cursor = Some(last);
        }
        let mut walk = Vec::new();
        l.for_each(|p| {
            if !p.ends_with(".png") {
                walk.push(p.to_string());
            }
        });
        assert_eq!(all, walk, "same order as for_each");

        // The cursor may be gone: the walk goes on from where it was.
        // Folders come before files at each level.
        assert_eq!(
            searchable(&l, Some("a/b/cc.h"), 9),
            vec!["a/b/d.h", "a/e.h", "z/y.h", "f.h"]
        );
        assert_eq!(
            searchable(&l, Some("a/gone/x.h"), 9),
            vec!["a/e.h", "z/y.h", "f.h"]
        );
        assert_eq!(searchable(&l, Some("m/x.h"), 9), vec!["z/y.h", "f.h"]);
        // A file: every folder of its level came before it.
        assert_eq!(searchable(&l, Some("e.h"), 9), vec!["f.h"]);
        assert_eq!(searchable(&l, Some("z/y.h"), 9), vec!["f.h"]);
        assert!(searchable(&l, Some("f.h"), 9).is_empty());
    }

    #[test]
    fn backslashes_are_separators() {
        let mut l = FileList::new();
        assert!(l.insert(r"Source\Game\Game.h"));
        assert!(l.contains("Source/Game/Game.h"));
        assert!(l.remove(r"Source\Game"));
        assert!(l.is_empty());
    }
}

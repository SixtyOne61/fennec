//! Compact list of the files fuzzy search can find.

/// Relative paths (`/`-separated) stored as a tree: each folder name is kept
/// once and files only store their own name in their folder, so there is no
/// string per full path. Paths are case-sensitive, as reported by the OS.
/// `\` is accepted as a separator on input.
#[derive(Debug, Clone)]
pub struct FileList {
    /// Folder nodes; `ROOT` is the project root. Freed slots are reused.
    nodes: Vec<Folder>,
    free: Vec<u32>,
    len: usize,
}

#[derive(Debug, Clone, Default)]
struct Folder {
    parent: u32,
    name: Box<str>,
    /// Sub-folder ids, sorted by name.
    folders: Vec<u32>,
    /// File names, sorted.
    files: Vec<Box<str>>,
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
        }
    }

    /// Number of files.
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Adds a file; `false` if it was already there or the path is empty.
    pub fn insert(&mut self, rel: &str) -> bool {
        if rel.ends_with(['/', '\\']) {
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
        let files = &mut self.nodes[cur as usize].files;
        match files.binary_search_by(|f| (**f).cmp(file)) {
            Ok(_) => false,
            Err(i) => {
                files.insert(i, (*file).into());
                self.len += 1;
                true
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
        let files = &mut self.nodes[cur as usize].files;
        if let Ok(i) = files.binary_search_by(|f| (**f).cmp(last)) {
            files.remove(i);
            self.len -= 1;
        } else if let Ok(i) = self.find_folder(cur, last) {
            let id = self.nodes[cur as usize].folders.remove(i);
            self.free_subtree(id);
        } else {
            return false;
        }
        self.prune(cur);
        true
    }

    pub fn contains(&self, rel: &str) -> bool {
        let comps = components(rel);
        let Some((file, folders)) = comps.split_last() else {
            return false;
        };
        self.folder(folders).is_some_and(|id| {
            self.nodes[id as usize]
                .files
                .binary_search_by(|f| (**f).cmp(file))
                .is_ok()
        })
    }

    /// Calls `f` with the relative path of every file, folders first in
    /// name order. The `&str` is only valid for the call (one buffer reused).
    pub fn for_each(&self, mut f: impl FnMut(&str)) {
        let mut buf = String::new();
        self.visit(ROOT, &mut buf, &mut f);
    }

    /// Releases spare capacity, e.g. after the initial walk.
    pub fn shrink_to_fit(&mut self) {
        for n in &mut self.nodes {
            n.folders.shrink_to_fit();
            n.files.shrink_to_fit();
        }
        self.nodes.shrink_to_fit();
        self.free.shrink_to_fit();
    }

    fn visit(&self, id: u32, buf: &mut String, f: &mut impl FnMut(&str)) {
        let node = &self.nodes[id as usize];
        let base = buf.len();
        for &child in &node.folders {
            buf.push_str(&self.nodes[child as usize].name);
            buf.push('/');
            self.visit(child, buf, f);
            buf.truncate(base);
        }
        for file in &node.files {
            buf.push_str(file);
            f(buf);
            buf.truncate(base);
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
            self.len -= node.files.len();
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

    /// All paths, allocated. Prefer [`FileList::for_each`].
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

    #[test]
    fn backslashes_are_separators() {
        let mut l = FileList::new();
        assert!(l.insert(r"Source\Game\Game.h"));
        assert!(l.contains("Source/Game/Game.h"));
        assert!(l.remove(r"Source\Game"));
        assert!(l.is_empty());
    }
}

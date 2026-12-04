//! A project as the explanation builders see it: its files and its index.

use super::context::CodeSource;
use fennec_files::ProjectFiles;
use fennec_index::{Index, Symbol, SymbolHit};
use std::path::{Component, Path};
use std::sync::Arc;

/// The biggest file read for an explanation, in bytes.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

pub struct ProjectCode {
    files: Arc<ProjectFiles>,
    index: Arc<Index>,
}

impl ProjectCode {
    pub fn new(files: Arc<ProjectFiles>, index: Arc<Index>) -> Self {
        Self { files, index }
    }
}

/// A relative path that stays inside the project: no `..`, no root, no drive.
fn is_inside(rel: &str) -> bool {
    !rel.is_empty()
        && Path::new(rel)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

impl CodeSource for ProjectCode {
    fn read(&self, file: &str) -> Option<String> {
        if !is_inside(file) {
            return None;
        }
        let path = self.files.root().join(file);
        let meta = std::fs::metadata(&path).ok()?;
        if !meta.is_file()
            || meta.len() > MAX_FILE_BYTES
            || fennec_files::cloud::is_cloud_only(&meta)
        {
            return None;
        }
        let bytes = std::fs::read(&path).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn symbols_in_file(&self, file: &str) -> Vec<Symbol> {
        self.index.symbols_in_file(file)
    }

    fn symbols_named(&self, name: &str) -> Vec<SymbolHit> {
        self.index.symbols_named(name)
    }

    fn resolve(&self, path: &str) -> Option<String> {
        let root = self.files.root();
        let path = path.trim();
        // Under the project, as written (absolute, or from the root)...
        if let Some(rel) = self.files.relative(Path::new(path))
            && root.join(&rel).is_file()
        {
            return Some(rel);
        }
        // ...or the longest tail of it that is a file of the project: a
        // build on another machine, or a path from a module's folder.
        let normalized = path.replace('\\', "/");
        let parts: Vec<&str> = normalized
            .split('/')
            .filter(|p| !p.is_empty() && *p != "." && !p.ends_with(':'))
            .collect();
        (0..parts.len()).map(|i| parts[i..].join("/")).find(|rel| {
            is_inside(rel) && !parts[parts.len() - 1].is_empty() && root.join(rel).is_file()
        })
    }
}

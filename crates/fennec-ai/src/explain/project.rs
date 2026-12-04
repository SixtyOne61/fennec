//! A project as the explanation builders see it: its files and its index,
//! and the engine's headers when they are attached (read-only, written
//! `Engine/...`).

use super::context::{CodeSource, is_engine_file};
use fennec_files::ProjectFiles;
use fennec_index::{Index, Symbol, SymbolHit};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// The biggest file read for an explanation, in bytes.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

pub struct ProjectCode {
    files: Arc<ProjectFiles>,
    index: Arc<Index>,
    /// The engine headers attached to `index`, if any.
    engine: Option<Arc<Index>>,
}

impl ProjectCode {
    pub fn new(files: Arc<ProjectFiles>, index: Arc<Index>) -> Self {
        let engine = index.engine();
        Self {
            files,
            index,
            engine,
        }
    }
}

/// A relative path that stays inside the project: no `..`, no root, no drive.
fn is_inside(rel: &str) -> bool {
    !rel.is_empty()
        && Path::new(rel)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// Where `file` (relative, `/`-separated) is on disk: in the project, else
/// for an `Engine/...` path, under `engine` (the folder that contains
/// `Engine/`). `None` for a path that would leave its root.
fn file_path(project: &Path, engine: Option<&Path>, file: &str) -> Option<PathBuf> {
    if !is_inside(file) {
        return None;
    }
    let path = project.join(file);
    if path.is_file() {
        return Some(path);
    }
    let engine = engine.filter(|_| is_engine_file(file))?;
    Some(engine.join(file))
}

impl CodeSource for ProjectCode {
    fn read(&self, file: &str) -> Option<String> {
        let engine = self.engine.as_ref().map(|e| e.root());
        let path = file_path(self.files.root(), engine, file)?;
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
        let symbols = self.index.symbols_in_file(file);
        match &self.engine {
            Some(engine) if symbols.is_empty() && is_engine_file(file) => {
                engine.symbols_in_file(file)
            }
            _ => symbols,
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_paths_read_from_the_engine_and_nothing_leaves_a_root() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("Game");
        let engine = dir.path().join("UE");
        let header = "Engine/Source/Runtime/Engine/Classes/GameFramework/Actor.h";
        std::fs::create_dir_all(project.join("Source")).unwrap();
        std::fs::write(project.join("Source/A.cpp"), "x").unwrap();
        std::fs::create_dir_all(engine.join(header).parent().unwrap()).unwrap();
        std::fs::write(engine.join(header), "class AActor;").unwrap();
        std::fs::write(dir.path().join("secret.txt"), "no").unwrap();

        assert_eq!(
            file_path(&project, Some(&engine), "Source/A.cpp"),
            Some(project.join("Source/A.cpp"))
        );
        assert_eq!(
            file_path(&project, Some(&engine), header),
            Some(engine.join(header))
        );
        // Without engine headers attached, an engine path is nothing.
        assert_eq!(file_path(&project, None, header), None);
        // Only `Engine/...` paths go to the engine.
        assert_eq!(file_path(&project, Some(&engine), "Source/B.cpp"), None);
        // Escapes are refused, from the project as from the engine.
        for escape in [
            "../secret.txt",
            "Engine/../../secret.txt",
            "Source/../../secret.txt",
            r"..\secret.txt",
            r"Engine\..\..\secret.txt",
            "C:/Windows/win.ini",
            "C:secret.txt",
            "/secret.txt",
            "",
        ] {
            assert_eq!(file_path(&project, Some(&engine), escape), None, "{escape}");
        }
    }
}

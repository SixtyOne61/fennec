//! "Open this path": decide which project file and provider to use.
//!
//! Rules (spec, "Opening a project"):
//! 1. A file is opened by the provider that scores it highest.
//! 2. In a folder, root files with the best score win (`.uproject` beats `.sln`);
//!    one winner opens directly, several ask the user.
//! 3. Nothing at the root: search two levels down and let the user pick.
//! 4. Still nothing: plain folder mode.

use crate::{ProjectError, ProjectProvider};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Candidate {
    pub provider: &'static str,
    pub file: PathBuf,
    pub score: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Resolution {
    Project { candidate: Candidate },
    Choose { candidates: Vec<Candidate> },
    PlainFolder { root: PathBuf },
}

/// Folders never worth scanning for project files.
const SKIPPED_DIRS: &[&str] = &[
    ".git",
    ".vs",
    ".idea",
    ".vscode",
    "node_modules",
    "target",
    "bin",
    "obj",
    "Binaries",
    "Intermediate",
    "Saved",
    "DerivedDataCache",
    "Content",
];

const MAX_DEPTH: usize = 2;

/// How many folders `find_project_dir` climbs.
const MAX_UP: usize = 10;

fn best(file: &Path, providers: &[Arc<dyn ProjectProvider>]) -> Option<Candidate> {
    providers
        .iter()
        .filter_map(|p| {
            p.detect(file).map(|score| Candidate {
                provider: p.id(),
                file: file.to_path_buf(),
                score,
            })
        })
        .max_by_key(|c| c.score)
}

fn candidates_in(
    dir: &Path,
    providers: &[Arc<dyn ProjectProvider>],
) -> std::io::Result<(Vec<Candidate>, Vec<PathBuf>)> {
    let mut found = Vec::new();
    let mut subdirs = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let ty = entry.file_type()?;
        if ty.is_dir() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with('.') && !SKIPPED_DIRS.contains(&name.as_ref()) {
                subdirs.push(path);
            }
        } else if let Some(c) = best(&path, providers) {
            found.push(c);
        }
    }
    found.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.file.cmp(&b.file)));
    subdirs.sort();
    Ok((found, subdirs))
}

/// Nearest folder at or above the folder of `file` that holds a project file
/// at its root (looks up at most `MAX_UP` levels, root files only).
pub fn find_project_dir(file: &Path, providers: &[Arc<dyn ProjectProvider>]) -> Option<PathBuf> {
    file.ancestors()
        .skip(1)
        .take(MAX_UP)
        .find(|dir| candidates_in(dir, providers).is_ok_and(|(found, _)| !found.is_empty()))
        .map(Path::to_path_buf)
}

pub fn resolve_open_path(
    path: &Path,
    providers: &[Arc<dyn ProjectProvider>],
) -> Result<Resolution, ProjectError> {
    if path.is_file() {
        return best(path, providers)
            .map(|candidate| Resolution::Project { candidate })
            .ok_or_else(|| ProjectError::Unsupported(path.display().to_string()));
    }
    if !path.is_dir() {
        return Err(ProjectError::Invalid(format!(
            "{} does not exist",
            path.display()
        )));
    }

    let (root, mut queue) = candidates_in(path, providers)?;
    if let Some(top) = root.first().map(|c| c.score) {
        let mut winners: Vec<Candidate> = root.into_iter().filter(|c| c.score == top).collect();
        return Ok(if winners.len() == 1 {
            Resolution::Project {
                candidate: winners.remove(0),
            }
        } else {
            Resolution::Choose {
                candidates: winners,
            }
        });
    }

    let mut found = Vec::new();
    for _depth in 1..=MAX_DEPTH {
        let mut next = Vec::new();
        for dir in queue {
            // Unreadable subfolders are skipped, not fatal.
            if let Ok((mut c, sub)) = candidates_in(&dir, providers) {
                found.append(&mut c);
                next.extend(sub);
            }
        }
        queue = next;
    }
    if found.is_empty() {
        return Ok(Resolution::PlainFolder {
            root: path.to_path_buf(),
        });
    }
    found.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.file.cmp(&b.file)));
    Ok(Resolution::Choose { candidates: found })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Project, ProjectError};
    use std::fs;

    struct Ext(&'static str, &'static str, u8);
    impl ProjectProvider for Ext {
        fn id(&self) -> &'static str {
            self.0
        }
        fn detect(&self, file: &Path) -> Option<u8> {
            (file.extension()? == self.1).then_some(self.2)
        }
        fn load(&self, _: &Path) -> Result<Box<dyn Project>, ProjectError> {
            unimplemented!()
        }
    }

    fn providers() -> Vec<Arc<dyn ProjectProvider>> {
        vec![
            Arc::new(Ext("unreal", "uproject", 100)),
            Arc::new(Ext("dotnet", "sln", 50)),
            Arc::new(Ext("dotnet", "csproj", 40)),
        ]
    }

    fn touch(root: &Path, rel: &str) -> PathBuf {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "").unwrap();
        p
    }

    #[test]
    fn uproject_wins_over_sln_at_root() {
        let t = tempfile::tempdir().unwrap();
        let up = touch(t.path(), "Game.uproject");
        touch(t.path(), "Game.sln");
        let r = resolve_open_path(t.path(), &providers()).unwrap();
        assert_eq!(
            r,
            Resolution::Project {
                candidate: Candidate {
                    provider: "unreal",
                    file: up,
                    score: 100
                }
            }
        );
    }

    #[test]
    fn several_slns_ask_the_user() {
        let t = tempfile::tempdir().unwrap();
        touch(t.path(), "A.sln");
        touch(t.path(), "B.sln");
        touch(t.path(), "Tool.csproj");
        let Resolution::Choose { candidates } = resolve_open_path(t.path(), &providers()).unwrap()
        else {
            panic!()
        };
        assert_eq!(candidates.len(), 2);
        assert!(candidates.iter().all(|c| c.score == 50));
    }

    #[test]
    fn searches_two_levels_and_skips_build_folders() {
        let t = tempfile::tempdir().unwrap();
        touch(t.path(), "src/App/App.csproj");
        touch(t.path(), "games/Shooter/Shooter.uproject");
        touch(t.path(), "a/b/c/TooDeep.sln");
        touch(t.path(), "node_modules/x/X.sln");
        let Resolution::Choose { candidates } = resolve_open_path(t.path(), &providers()).unwrap()
        else {
            panic!()
        };
        let names: Vec<_> = candidates
            .iter()
            .map(|c| c.file.file_name().unwrap().to_str().unwrap())
            .collect();
        assert_eq!(names, vec!["Shooter.uproject", "App.csproj"]);
    }

    #[test]
    fn empty_folder_is_plain() {
        let t = tempfile::tempdir().unwrap();
        touch(t.path(), "notes/readme.md");
        assert_eq!(
            resolve_open_path(t.path(), &providers()).unwrap(),
            Resolution::PlainFolder {
                root: t.path().to_path_buf()
            }
        );
    }

    #[test]
    fn file_paths() {
        let t = tempfile::tempdir().unwrap();
        let sln = touch(t.path(), "A.sln");
        assert!(matches!(
            resolve_open_path(&sln, &providers()).unwrap(),
            Resolution::Project { .. }
        ));
        let md = touch(t.path(), "x.md");
        assert!(resolve_open_path(&md, &providers()).is_err());
    }

    #[test]
    fn finds_the_project_folder_above_a_file() {
        let t = tempfile::tempdir().unwrap();
        touch(t.path(), "Game.uproject");
        let cpp = touch(t.path(), "Source/Game/Private/a.cpp");
        assert_eq!(
            find_project_dir(&cpp, &providers()).as_deref(),
            Some(t.path())
        );
        let other = tempfile::tempdir().unwrap();
        let lone = touch(other.path(), "a.cpp");
        // Nothing within reach holds a project (the temp folder's parents do not).
        let found = find_project_dir(&lone, &providers());
        assert_ne!(found.as_deref(), Some(t.path()));
    }
}

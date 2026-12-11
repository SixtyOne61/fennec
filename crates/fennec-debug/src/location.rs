//! Where the viewer shows a stop: the first frame of the stopped thread,
//! from the top, whose source file is on this machine.
//!
//! The PDB files give the source paths of the machine that built the code.
//! The project's are usually where they were built; a launcher engine was
//! built elsewhere (`D:\build\++UE5\Sync\Engine\Source\...`). A path is
//! looked for as is, then under the project root, then under the engine
//! root, from the folder of the same name (the project's folder, or
//! `Engine`).

use serde_json::Value;
use std::path::{Path, PathBuf};

/// A file and line (from 1) to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub path: PathBuf,
    pub line: u32,
    /// Position of its frame in the stack (0: the top).
    pub frame: usize,
}

/// The parts of a path, `/` and `\` alike, without `\\?\` and empty parts.
fn parts(path: &str) -> Vec<&str> {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    path.split(['\\', '/'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect()
}

/// `base` joined with what follows each part of `pdb` named `folder` (case
/// ignored), the first such part first: the project's folder or `Engine`
/// can appear again below it (`Bastion/Source/Bastion`,
/// `Engine/Source/Runtime/Engine`).
fn rebased(pdb: &[&str], folder: &str, base: &Path, keep_folder: bool) -> Vec<PathBuf> {
    if pdb.contains(&"..") {
        return Vec::new();
    }
    pdb.iter()
        .enumerate()
        .filter(|(_, p)| p.eq_ignore_ascii_case(folder))
        .map(|(at, _)| if keep_folder { at } else { at + 1 })
        .filter(|&from| from < pdb.len())
        .map(|from| {
            pdb[from..]
                .iter()
                .fold(base.to_path_buf(), |p, c| p.join(c))
        })
        .collect()
}

/// The local file of a source path from a PDB: as is, else in the project
/// (`root`), else in the engine (`engine_root`, the folder that contains
/// `Engine/`). `exists` says whether a file is there.
pub fn local_source(
    pdb: &str,
    root: &Path,
    engine_root: Option<&Path>,
    exists: &impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let as_is = PathBuf::from(pdb);
    if as_is.is_absolute() && exists(&as_is) {
        return Some(as_is);
    }
    let pdb = parts(pdb);
    let in_project = root
        .file_name()
        .and_then(|n| n.to_str())
        .map(|name| rebased(&pdb, name, root, false))
        .unwrap_or_default();
    let in_engine = engine_root
        .map(|e| rebased(&pdb, "Engine", e, true))
        .unwrap_or_default();
    in_project.into_iter().chain(in_engine).find(|p| exists(p))
}

/// The location to show for a `stackTrace` answer: the first frame, from
/// the top, with a source file found on this machine.
pub fn stop_location(
    stack: &Value,
    root: &Path,
    engine_root: Option<&Path>,
    exists: &impl Fn(&Path) -> bool,
) -> Option<Location> {
    let frames = stack.get("stackFrames")?.as_array()?;
    frames.iter().enumerate().find_map(|(i, f)| {
        let line = f.get("line").and_then(Value::as_u64)?;
        let line = u32::try_from(line).ok().filter(|l| *l > 0)?;
        let pdb = f.get("source")?.get("path")?.as_str()?;
        let path = local_source(pdb, root, engine_root, exists)?;
        Some(Location {
            path,
            line,
            frame: i,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn on_disk(files: &[&str]) -> impl Fn(&Path) -> bool {
        let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
        move |p: &Path| files.iter().any(|f| f == p)
    }

    #[test]
    fn a_source_path_is_found_as_is_then_in_the_project_then_in_the_engine() {
        let root = Path::new(r"C:\Dev\Bastion");
        let engine = Path::new(r"C:\Epic\UE_5.5");
        let exists = on_disk(&[
            r"C:\Dev\Bastion\Source\Bastion\Hero.cpp",
            r"C:\Epic\UE_5.5\Engine\Source\Runtime\Core\Private\Misc\AssertionMacros.cpp",
            r"C:\Epic\UE_5.5\Engine\Source\Runtime\Engine\Private\Actor.cpp",
        ]);
        // `Engine` appears twice.
        assert_eq!(
            local_source(
                r"D:\build\++UE5\Sync\Engine\Source\Runtime\Engine\Private\Actor.cpp",
                root,
                Some(engine),
                &exists
            ),
            Some(engine.join(r"Engine\Source\Runtime\Engine\Private\Actor.cpp"))
        );
        // Built here.
        assert_eq!(
            local_source(
                r"C:\Dev\Bastion\Source\Bastion\Hero.cpp",
                root,
                Some(engine),
                &exists
            ),
            Some(PathBuf::from(r"C:\Dev\Bastion\Source\Bastion\Hero.cpp"))
        );
        // The project built in another folder.
        assert_eq!(
            local_source(
                r"D:\Work\Bastion\Source\Bastion\Hero.cpp",
                root,
                Some(engine),
                &exists
            ),
            Some(root.join(r"Source\Bastion\Hero.cpp"))
        );
        // A launcher engine, built on Epic's machines.
        assert_eq!(
            local_source(
                "D:/build/++UE5/Sync/Engine/Source/Runtime/Core/Private/Misc/AssertionMacros.cpp",
                root,
                Some(engine),
                &exists
            ),
            Some(engine.join(r"Engine\Source\Runtime\Core\Private\Misc\AssertionMacros.cpp"))
        );
        // Not on this machine (the CRT, Windows).
        assert_eq!(
            local_source(
                r"D:\a\_work\1\s\src\vctools\crt\vcstartup\src\exe_common.inl",
                root,
                Some(engine),
                &exists
            ),
            None
        );
        assert_eq!(
            local_source(r"D:\x\Engine\..\..\secret.cpp", root, Some(engine), &exists),
            None
        );
    }

    #[test]
    fn the_stop_shows_the_first_frame_with_a_source_on_this_machine() {
        let root = Path::new(r"C:\Dev\Bastion");
        let exists = on_disk(&[r"C:\Dev\Bastion\Source\Bastion\Hero.cpp"]);
        let stack = json!({"stackFrames": [
            {"id": 1, "name": "KERNELBASE!DebugBreak", "line": 0, "presentationHint": "subtle"},
            {"id": 2, "name": "ucrtbase!abort", "line": 12,
             "source": {"path": r"D:\a\crt\abort.cpp"}},
            {"id": 3, "name": "Bastion!AHero::Tick", "line": 42,
             "source": {"path": r"C:\Dev\Bastion\Source\Bastion\Hero.cpp"}},
            {"id": 4, "name": "Bastion!AHero::Other", "line": 7,
             "source": {"path": r"C:\Dev\Bastion\Source\Bastion\Hero.cpp"}},
        ]});
        assert_eq!(
            stop_location(&stack, root, None, &exists),
            Some(Location {
                path: root.join(r"Source\Bastion\Hero.cpp"),
                line: 42,
                frame: 2
            })
        );
        assert_eq!(
            stop_location(&json!({"stackFrames": []}), root, None, &exists),
            None
        );
        assert_eq!(stop_location(&json!({}), root, None, &exists), None);
    }
}

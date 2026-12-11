//! The call stack for the Debug panel: the frames of a `stackTrace` answer
//! as the panel shows them (function, module, local source file, project
//! or engine).
//!
//! The host names a frame `module!function` when it has a symbol, and
//! `image+0xoffset` (or a bare address) when it has none. Its source path
//! is the one in the PDB, looked for on this machine as for the stop
//! location ([`crate::location::local_source`]).

use crate::location::local_source;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Frames read at a time: at a stop, then by "Load more".
pub const PAGE: u32 = 50;

/// Where a frame's code comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Its source file is in the project.
    Project,
    /// Its source file is in the engine.
    Engine,
    /// No source file on this machine (Windows, the CRT, no symbols), or
    /// one elsewhere: shown with the engine frames.
    Other,
}

/// One frame of the stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// The host's frame id (for the frame's variables).
    pub id: i64,
    /// The function, without its module; `image+0xoffset` without symbols.
    pub function: String,
    /// The module's image (`UnrealEditor-Engine.dll`), when known.
    pub module: Option<String>,
    /// The source file on this machine.
    pub path: Option<PathBuf>,
    /// The source file as the PDB has it, when it is not on this machine.
    pub pdb_path: Option<String>,
    /// From 1; 0 without a source line.
    pub line: u32,
    pub origin: Origin,
}

/// `module!function` split in two; a name without `!` is a function (or an
/// address) alone.
fn split_name(name: &str) -> (Option<&str>, &str) {
    match name.split_once('!') {
        Some((module, function)) if !module.is_empty() && !function.is_empty() => {
            (Some(module), function)
        }
        _ => (None, name),
    }
}

/// Where `path` is: in the project (`root`), in the engine (`engine_root`,
/// which contains `Engine/`), or elsewhere. Case and separators ignored.
pub fn origin_of(path: &Path, root: &Path, engine_root: Option<&Path>) -> Origin {
    let key = |p: &Path| {
        let mut s = p.to_string_lossy().replace('/', "\\").to_lowercase();
        while s.ends_with('\\') {
            s.pop();
        }
        s
    };
    let file = key(path);
    let under = |base: &Path| {
        let base = key(base);
        !base.is_empty()
            && file.len() > base.len()
            && file.starts_with(&base)
            && file[base.len()..].starts_with('\\')
    };
    if under(root) {
        Origin::Project
    } else if engine_root.is_some_and(|e| under(&e.join("Engine"))) {
        Origin::Engine
    } else {
        Origin::Other
    }
}

/// The frames of a `stackTrace` answer, and its `totalFrames` (the count
/// of frames read when the host does not say).
pub fn frames(
    stack: &Value,
    root: &Path,
    engine_root: Option<&Path>,
    exists: &impl Fn(&Path) -> bool,
) -> (Vec<Frame>, usize) {
    let list = stack
        .get("stackFrames")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let frames: Vec<Frame> = list
        .iter()
        .map(|f| frame(f, root, engine_root, exists))
        .collect();
    let total = stack
        .get("totalFrames")
        .and_then(Value::as_u64)
        .and_then(|t| usize::try_from(t).ok())
        .unwrap_or(frames.len());
    (frames, total)
}

fn frame(
    f: &Value,
    root: &Path,
    engine_root: Option<&Path>,
    exists: &impl Fn(&Path) -> bool,
) -> Frame {
    let name = f.get("name").and_then(Value::as_str).unwrap_or("?");
    let (symbol_module, function) = split_name(name);
    let module = f
        .get("moduleId")
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty())
        .or(symbol_module)
        .map(str::to_string);
    let line = f
        .get("line")
        .and_then(Value::as_u64)
        .and_then(|l| u32::try_from(l).ok())
        .unwrap_or(0);
    let pdb = f
        .get("source")
        .and_then(|s| s.get("path"))
        .and_then(Value::as_str)
        .filter(|_| line > 0);
    let path = pdb.and_then(|p| local_source(p, root, engine_root, exists));
    let origin = path
        .as_deref()
        .map_or(Origin::Other, |p| origin_of(p, root, engine_root));
    Frame {
        id: f.get("id").and_then(Value::as_i64).unwrap_or(0),
        function: function.to_string(),
        module,
        pdb_path: pdb.filter(|_| path.is_none()).map(str::to_string),
        path,
        line,
        origin,
    }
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
    fn names_are_split_into_module_and_function() {
        assert_eq!(
            split_name("Bastion!AHero::Tick"),
            (Some("Bastion"), "AHero::Tick")
        );
        assert_eq!(
            split_name("UnrealEditor-Engine.dll+0x1a2b3c"),
            (None, "UnrealEditor-Engine.dll+0x1a2b3c")
        );
        assert_eq!(
            split_name("0x00007ff6a1b2c3d4"),
            (None, "0x00007ff6a1b2c3d4")
        );
        assert_eq!(split_name("!odd"), (None, "!odd"));
    }

    #[test]
    fn a_frame_is_in_the_project_in_the_engine_or_elsewhere() {
        let root = Path::new(r"C:\Dev\Bastion");
        let engine = Path::new(r"C:\Epic\UE_5.5");
        let origin = |p: &str| origin_of(Path::new(p), root, Some(engine));
        assert_eq!(
            origin(r"C:\Dev\Bastion\Source\Bastion\Hero.cpp"),
            Origin::Project
        );
        assert_eq!(
            origin("c:/dev/bastion/Source/Bastion/Hero.cpp"),
            Origin::Project
        );
        assert_eq!(
            origin(r"C:\Epic\UE_5.5\Engine\Source\Runtime\Engine\Private\Actor.cpp"),
            Origin::Engine
        );
        // A folder that only starts like the project's.
        assert_eq!(origin(r"C:\Dev\Bastion2\Source\X.cpp"), Origin::Other);
        assert_eq!(origin(r"C:\Epic\UE_5.5\Other\X.cpp"), Origin::Other);
        assert_eq!(
            origin_of(Path::new(r"C:\Epic\UE_5.5\Engine\X.cpp"), root, None),
            Origin::Other
        );
    }

    #[test]
    fn frames_get_their_local_file_module_and_origin() {
        let root = Path::new(r"C:\Dev\Bastion");
        let engine = Path::new(r"C:\Epic\UE_5.5");
        let exists = on_disk(&[
            r"C:\Dev\Bastion\Source\Bastion\Hero.cpp",
            r"C:\Epic\UE_5.5\Engine\Source\Runtime\Engine\Private\Actor.cpp",
        ]);
        let stack = json!({"totalFrames": 120, "stackFrames": [
            {"id": 1, "name": "Bastion!AHero::Tick", "line": 42, "moduleId": "UnrealEditor-Bastion.dll",
             "source": {"path": r"D:\Work\Bastion\Source\Bastion\Hero.cpp"}},
            {"id": 2, "name": "UnrealEditor_Engine!AActor::TickActor", "line": 1080,
             "source": {"path": r"D:\build\++UE5\Sync\Engine\Source\Runtime\Engine\Private\Actor.cpp"}},
            {"id": 3, "name": "UnrealEditor-Core.dll+0x1a2b3c", "line": 0,
             "moduleId": "UnrealEditor-Core.dll", "presentationHint": "subtle"},
            {"id": 4, "name": "ucrtbase!abort", "line": 12, "source": {"path": r"D:\a\crt\abort.cpp"}},
        ]});
        let (frames, total) = frames(&stack, root, Some(engine), &exists);
        assert_eq!(total, 120);
        assert_eq!(
            frames[0],
            Frame {
                id: 1,
                function: "AHero::Tick".into(),
                module: Some("UnrealEditor-Bastion.dll".into()),
                path: Some(root.join(r"Source\Bastion\Hero.cpp")),
                pdb_path: None,
                line: 42,
                origin: Origin::Project,
            }
        );
        assert_eq!(frames[1].function, "AActor::TickActor");
        assert_eq!(frames[1].module.as_deref(), Some("UnrealEditor_Engine"));
        assert_eq!(
            frames[1].path,
            Some(engine.join(r"Engine\Source\Runtime\Engine\Private\Actor.cpp"))
        );
        assert_eq!(frames[1].origin, Origin::Engine);
        assert_eq!(frames[2].function, "UnrealEditor-Core.dll+0x1a2b3c");
        assert_eq!(frames[2].module.as_deref(), Some("UnrealEditor-Core.dll"));
        assert_eq!((frames[2].path.clone(), frames[2].line), (None, 0));
        assert_eq!(frames[2].origin, Origin::Other);
        // Not on this machine: the PDB's path, for the copied text.
        assert_eq!(frames[3].path, None);
        assert_eq!(frames[3].pdb_path.as_deref(), Some(r"D:\a\crt\abort.cpp"));
        assert_eq!(frames[3].origin, Origin::Other);

        let (none, total) = frames_of_nothing();
        assert!(none.is_empty());
        assert_eq!(total, 0);
    }

    fn frames_of_nothing() -> (Vec<Frame>, usize) {
        frames(&json!({}), Path::new(r"C:\P"), None, &|_| true)
    }
}

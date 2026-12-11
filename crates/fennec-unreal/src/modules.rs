//! The Unreal module a source file belongs to, and the editor images it is
//! compiled into: the debugger looks for a breakpoint's file only there.

use std::path::Path;

/// Folders walked up from a file before giving up.
const MAX_DEPTH: usize = 16;

/// The module holding `file`: the name of the nearest `<Name>.Build.cs`
/// above it, in a project, a plugin or the engine. `None` when there is
/// none before a `Source` folder (a `.Target.cs`) or the top of the disk.
pub fn source_module(file: &Path) -> Option<String> {
    for dir in file.ancestors().skip(1).take(MAX_DEPTH) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if let Some(module) = name
                    .strip_suffix(".Build.cs")
                    .or_else(|| name.strip_suffix(".build.cs"))
                    && !module.is_empty()
                {
                    return Some(module.to_string());
                }
            }
        }
        if dir
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("Source"))
        {
            return None;
        }
    }
    None
}

/// Image stems of the editor builds of `module`: `UnrealEditor-<Module>`
/// (matches `UnrealEditor-<Module>.dll`, `-Win64-DebugGame.dll` and Live
/// Coding patches).
pub fn editor_image_stems(module: &str) -> Vec<String> {
    vec![format!("UnrealEditor-{module}")]
}

/// The image stems for a breakpoint in `file`; empty when its module is not
/// found (the debugger then searches every module).
pub fn breakpoint_image_stems(file: &Path) -> Vec<String> {
    source_module(file)
        .map(|m| editor_image_stems(&m))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn touch(root: &Path, rel: &str) -> std::path::PathBuf {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "").unwrap();
        path
    }

    #[test]
    fn module_of_a_project_plugin_or_engine_file() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        touch(root, "Game/Source/Game/Game.Build.cs");
        let file = touch(root, "Game/Source/Game/Private/Sub/Actor.cpp");
        assert_eq!(source_module(&file).as_deref(), Some("Game"));
        touch(
            root,
            "Game/Plugins/Tool/Source/ToolRuntime/ToolRuntime.Build.cs",
        );
        let file = touch(root, "Game/Plugins/Tool/Source/ToolRuntime/Public/Tool.h");
        assert_eq!(source_module(&file).as_deref(), Some("ToolRuntime"));
        touch(root, "UE/Engine/Source/Runtime/Core/Core.Build.cs");
        let file = touch(root, "UE/Engine/Source/Runtime/Core/Private/Misc/Paths.cpp");
        assert_eq!(source_module(&file).as_deref(), Some("Core"));
        assert_eq!(
            breakpoint_image_stems(&file),
            vec!["UnrealEditor-Core".to_string()]
        );
    }

    #[test]
    fn the_nearest_module_wins() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        touch(root, "Source/Game/Game.Build.cs");
        touch(root, "Source/Game/Inner/Inner.Build.cs");
        let file = touch(root, "Source/Game/Inner/Private/A.cpp");
        assert_eq!(source_module(&file).as_deref(), Some("Inner"));
    }

    #[test]
    fn no_module_above_a_source_folder() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        touch(root, "Game.Build.cs");
        // The search stops at `Source`: the Build.cs above it is not read.
        let file = touch(root, "Source/Game.Target.cs");
        assert_eq!(source_module(&file), None);
        assert!(breakpoint_image_stems(&file).is_empty());
    }
}

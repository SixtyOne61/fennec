//! Source paths of breakpoints against the paths in the PDB files: compared
//! case-insensitively, `/` and `\` alike.

/// `path` lowercased, with `\` separators, no `\\?\` prefix, no repeated or
/// trailing separator and no `.` component.
pub fn normalize(path: &str) -> String {
    let path = path.replace('/', "\\");
    let path = path
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| path.strip_prefix(r"\\?\").map(str::to_string))
        .unwrap_or(path);
    let unc = path.starts_with(r"\\");
    let parts: Vec<&str> = path
        .split('\\')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    let joined = parts.join("\\").to_lowercase();
    if unc { format!(r"\\{joined}") } else { joined }
}

/// The path with `\` separators, as given to DbgEng.
pub fn backslashes(path: &str) -> String {
    path.replace('/', "\\")
}

/// How well a path from the PDB matches the breakpoint's file: `Exact`, or
/// the same file under another root (an engine built on another machine)
/// when at least the last [`MIN_SUFFIX`] components agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Match {
    None,
    Suffix,
    Exact,
}

/// Components that must agree for a [`Match::Suffix`]: the file, its folder
/// and the one above (`Private/Foo/Bar.cpp`).
pub const MIN_SUFFIX: usize = 3;

pub fn matches(breakpoint: &str, pdb: &str) -> Match {
    let a = normalize(breakpoint);
    let b = normalize(pdb);
    if a == b {
        return Match::Exact;
    }
    let same = a
        .rsplit('\\')
        .zip(b.rsplit('\\'))
        .take_while(|(x, y)| x == y)
        .count();
    if same >= MIN_SUFFIX {
        Match::Suffix
    } else {
        Match::None
    }
}

/// The folder of a module's image, for the symbol path; `None` for a bare
/// name.
pub fn folder_of(image: &str) -> Option<String> {
    let image = backslashes(image);
    let (folder, _) = image.rsplit_once('\\')?;
    (!folder.is_empty()).then(|| folder.to_string())
}

/// Whether a module's image (a path or a file name) is one of `stems`, the
/// image names a source file can be compiled into: its file name is a stem
/// followed by `.` or `-`, case ignored, and `-` taken as `_` (DbgEng may
/// name an image after its PDB, `fennec_debuggee.exe` for
/// `fennec-debuggee.exe`). `UnrealEditor-Game` is `UnrealEditor-Game.dll`,
/// `UnrealEditor-Game-Win64-DebugGame.dll` and a Live Coding patch
/// `UnrealEditor-Game.patch_0.exe`, not `UnrealEditor-GameDebug.dll`.
pub fn image_matches(image: &str, stems: &[String]) -> bool {
    let plain = |s: &str| s.to_lowercase().replace('-', "_");
    let name = plain(image.rsplit(['\\', '/']).next().unwrap_or(image));
    stems.iter().any(|stem| {
        name.strip_prefix(&plain(stem))
            .is_some_and(|rest| rest.starts_with(['.', '_']))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_case_separators_and_prefixes() {
        assert_eq!(normalize(r"C:\Src\Game/Foo.cpp"), r"c:\src\game\foo.cpp");
        assert_eq!(normalize(r"\\?\C:\a\\b\.\c.h"), r"c:\a\b\c.h");
        assert_eq!(
            normalize(r"\\?\UNC\server\share\x.cpp"),
            r"\\server\share\x.cpp"
        );
        assert_eq!(normalize("//server/share/x.cpp"), r"\\server\share\x.cpp");
        assert_eq!(normalize(r"C:\a\b\"), r"c:\a\b");
    }

    #[test]
    fn matches_exactly_whatever_the_case_and_slashes() {
        assert_eq!(
            matches(
                "c:/Project/Source/Game/Actor.cpp",
                r"C:\project\source\GAME\Actor.cpp"
            ),
            Match::Exact
        );
    }

    #[test]
    fn matches_the_same_file_under_another_root() {
        assert_eq!(
            matches(
                r"C:\Epic\UE_5.4\Engine\Source\Runtime\Core\Private\Misc\Foo.cpp",
                r"D:\build\++UE5\Sync\Engine\Source\Runtime\Core\Private\Misc\Foo.cpp"
            ),
            Match::Suffix
        );
    }

    #[test]
    fn a_shared_file_name_alone_is_not_a_match() {
        assert_eq!(
            matches(r"C:\a\Game\Utils.cpp", r"C:\b\Tools\Utils.cpp"),
            Match::None
        );
        assert_eq!(
            matches(r"C:\x\Game\Utils.cpp", r"C:\y\Game\Utils.cpp"),
            Match::None
        );
    }

    #[test]
    fn folder_of_an_image() {
        assert_eq!(
            folder_of(r"C:\UE\Engine\Binaries\Win64\UnrealEditor.exe").as_deref(),
            Some(r"C:\UE\Engine\Binaries\Win64")
        );
        assert_eq!(folder_of("C:/a/b.dll").as_deref(), Some(r"C:\a"));
        assert_eq!(folder_of("ntdll.dll"), None);
    }

    #[test]
    fn images_of_a_stem() {
        let stems = vec!["UnrealEditor-Powerz".to_string()];
        for image in [
            "UnrealEditor-Powerz.dll",
            r"C:\P\Binaries\Win64\UnrealEditor-Powerz-Win64-DebugGame.dll",
            "c:/p/binaries/win64/unrealeditor-powerz.patch_0.exe",
            "UnrealEditor_Powerz.dll",
        ] {
            assert!(image_matches(image, &stems), "{image}");
        }
        for image in [
            "UnrealEditor-PowerzDebug.dll",
            "UnrealEditor-Powerz",
            "UnrealEditor-Engine.dll",
            r"C:\UnrealEditor-Powerz\x.dll",
        ] {
            assert!(!image_matches(image, &stems), "{image}");
        }
        assert!(!image_matches("UnrealEditor-Powerz.dll", &[]));
        assert!(image_matches(
            "fennec_debuggee.exe",
            &["fennec-debuggee".to_string()]
        ));
    }
}

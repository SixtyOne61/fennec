//! Compiler output: MSVC, MSBuild / dotnet, Unreal Header Tool, linkers and clang.

use crate::{Diagnostic, Location, Severity};
use regex::Regex;
use std::path::PathBuf;
use std::sync::OnceLock;

struct Patterns {
    /// `file(line[,col]): error C1234: message [project]` (MSVC, MSBuild, UHT).
    paren: Regex,
    /// `file:line[:col]: error: message` (clang, gcc).
    colon: Regex,
    /// `origin : error CODE: message` (linker, MSBuild without a file).
    no_location: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        paren: Regex::new(
            r"^\s*(?:\d+>)?(?P<file>[^\s(][^(]*?)\((?P<line>\d+)(?:,(?P<col>\d+))?(?:,\d+,\d+)?\)\s*:\s*(?P<sev>fatal error|error|warning|note|Error|Warning)(?:\s+(?P<code>[A-Za-z]+\d+))?\s*:\s*(?P<msg>.*?)\s*$",
        )
        .expect("paren regex"),
        colon: Regex::new(
            r#"^\s*(?P<file>(?:[A-Za-z]:)?[^:*?"<>|]+):(?P<line>\d+):(?:(?P<col>\d+):)?\s*(?P<sev>fatal error|error|warning|note):\s*(?P<msg>.*?)\s*$"#,
        )
        .expect("colon regex"),
        no_location: Regex::new(
            r"^\s*(?:\d+>)?(?P<origin>[^:]+?)\s*:\s*(?P<sev>fatal error|error|warning)\s+(?P<code>[A-Za-z]+\d+)\s*:\s*(?P<msg>.*?)\s*$",
        )
        .expect("no-location regex"),
    })
}

fn project_suffix() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"\s+\[[^\]]+\.(?:\w*proj|slnx?)\]$").expect("project suffix regex")
    })
}

/// What a single line turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Parsed {
    Diagnostic(Diagnostic),
    Note(String),
}

fn severity(word: &str) -> Option<Severity> {
    match word.to_ascii_lowercase().as_str() {
        "fatal error" | "error" => Some(Severity::Error),
        "warning" => Some(Severity::Warning),
        _ => None,
    }
}

fn clean_message(msg: &str) -> String {
    project_suffix().replace(msg, "").into_owned()
}

fn parse(line: &str) -> Option<Parsed> {
    let p = patterns();
    if let Some(c) = p.paren.captures(line).or_else(|| p.colon.captures(line)) {
        let msg = clean_message(&c["msg"]);
        let Some(sev) = severity(&c["sev"]) else {
            return Some(Parsed::Note(format!(
                "{}({}): {}",
                c["file"].trim(),
                &c["line"],
                msg
            )));
        };
        let mut d = Diagnostic::new(sev, msg);
        d.code = c.name("code").map(|m| m.as_str().to_string());
        d.location = Some(Location {
            file: PathBuf::from(c["file"].trim()),
            line: c["line"].parse().unwrap_or(0),
            column: c.name("col").and_then(|m| m.as_str().parse().ok()),
        });
        return Some(Parsed::Diagnostic(d));
    }
    if let Some(c) = p.no_location.captures(line) {
        let sev = severity(&c["sev"])?;
        let mut d = Diagnostic::new(sev, clean_message(&c["msg"]));
        d.code = Some(c["code"].to_string());
        let origin = c["origin"].trim();
        if !origin.is_empty() {
            d.details.push(format!("in {origin}"));
        }
        return Some(Parsed::Diagnostic(d));
    }
    None
}

/// Parses one line of compiler output. Notes return `None`; use
/// [`BuildLineParser`] to attach them to the preceding diagnostic.
pub fn parse_build_line(line: &str) -> Option<Diagnostic> {
    match parse(line)? {
        Parsed::Diagnostic(d) => Some(d),
        Parsed::Note(_) => None,
    }
}

/// Result of feeding a line to [`BuildLineParser`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildEvent {
    New(Diagnostic),
    /// A `note:` line that belongs to the last diagnostic.
    Detail(String),
}

/// Stateful parser that attaches `note:` lines to the previous diagnostic.
#[derive(Debug, Default)]
pub struct BuildLineParser {
    has_diagnostic: bool,
}

impl BuildLineParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, line: &str) -> Option<BuildEvent> {
        match parse(line)? {
            Parsed::Diagnostic(d) => {
                self.has_diagnostic = true;
                Some(BuildEvent::New(d))
            }
            Parsed::Note(n) if self.has_diagnostic => Some(BuildEvent::Detail(n)),
            Parsed::Note(_) => None,
        }
    }
}

/// UnrealBuildTool refuses to build while Live Coding is active in a running editor.
pub fn is_live_coding_block(line: &str) -> bool {
    line.contains("Unable to build while Live Coding is active")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(line: &str) -> Diagnostic {
        parse_build_line(line).unwrap_or_else(|| panic!("no diagnostic for {line:?}"))
    }

    #[test]
    fn msvc_error_without_column() {
        let x = d(r"C:\Proj\Source\Hero.cpp(12): error C2065: 'Speed': undeclared identifier");
        assert_eq!(x.severity, Severity::Error);
        assert_eq!(x.code.as_deref(), Some("C2065"));
        assert_eq!(x.message, "'Speed': undeclared identifier");
        let loc = x.location.unwrap();
        assert_eq!(loc.file, PathBuf::from(r"C:\Proj\Source\Hero.cpp"));
        assert_eq!((loc.line, loc.column), (12, None));
    }

    #[test]
    fn msvc_warning_with_column_and_spaces_in_path() {
        let x = d(
            r"D:\My Games\Proj\Source\Hero.cpp(40,17): warning C4996: 'Foo': was declared deprecated",
        );
        assert_eq!(x.severity, Severity::Warning);
        let loc = x.location.unwrap();
        assert_eq!(loc.file, PathBuf::from(r"D:\My Games\Proj\Source\Hero.cpp"));
        assert_eq!((loc.line, loc.column), (40, Some(17)));
    }

    #[test]
    fn msbuild_dotnet_error_strips_project_suffix() {
        let x = d(
            r"C:\src\App\Program.cs(10,13): error CS0103: The name 'x' does not exist in the current context [C:\src\App\App.csproj]",
        );
        assert_eq!(x.code.as_deref(), Some("CS0103"));
        assert_eq!(
            x.message,
            "The name 'x' does not exist in the current context"
        );
        assert_eq!(x.location.unwrap().column, Some(13));
    }

    #[test]
    fn msbuild_multiproc_prefix() {
        let x = d(
            r"  3>C:\src\Lib\Lib.cs(1,1): warning CS8019: Unnecessary using directive. [C:\src\Lib\Lib.csproj]",
        );
        assert_eq!(x.severity, Severity::Warning);
        assert_eq!(
            x.location.unwrap().file,
            PathBuf::from(r"C:\src\Lib\Lib.cs")
        );
    }

    #[test]
    fn unreal_header_tool_error() {
        let x = d(
            r"C:\Proj\Source\Proj\Hero.h(23): Error: Unrecognized type 'FFoo' - type must be a UCLASS, USTRUCT, UENUM, or global delegate.",
        );
        assert_eq!(x.severity, Severity::Error);
        assert!(x.code.is_none());
        assert_eq!(x.location.unwrap().line, 23);
    }

    #[test]
    fn linker_errors_without_location() {
        let x = d(
            r#"Hero.cpp.obj : error LNK2019: unresolved external symbol "void __cdecl Foo(void)" referenced in function "Bar""#,
        );
        assert_eq!(x.code.as_deref(), Some("LNK2019"));
        assert!(x.location.is_none());
        assert_eq!(x.details, vec!["in Hero.cpp.obj"]);
        let y = d(r"UnrealEditor-Proj.dll : fatal error LNK1120: 1 unresolved externals");
        assert_eq!(y.severity, Severity::Error);
        let z = d(r"MSBUILD : error MSB1009: Project file does not exist.");
        assert_eq!(z.code.as_deref(), Some("MSB1009"));
    }

    #[test]
    fn clang_error_unix_and_windows_paths() {
        let x =
            d("/home/me/Proj/Source/Hero.cpp:12:5: error: use of undeclared identifier 'Speed'");
        let loc = x.location.unwrap();
        assert_eq!(loc.file, PathBuf::from("/home/me/Proj/Source/Hero.cpp"));
        assert_eq!((loc.line, loc.column), (12, Some(5)));
        let y = d(r"C:\Proj\Source\Hero.cpp:7:1: warning: unused variable 'a' [-Wunused-variable]");
        assert_eq!(y.severity, Severity::Warning);
        assert_eq!(
            y.location.unwrap().file,
            PathBuf::from(r"C:\Proj\Source\Hero.cpp")
        );
    }

    #[test]
    fn ignores_ordinary_output() {
        for line in [
            "[1/12] Compile [x64] Module.Proj.cpp",
            "Build succeeded.",
            "    0 Warning(s)",
            "Result: Failed (OtherCompilationError)",
            "Using bundled DotNet SDK version: 8.0.300",
            "LogInit: Display: Loading text-based GConfig....",
            "  Restored C:\\src\\App\\App.csproj (in 120 ms).",
        ] {
            assert!(
                parse_build_line(line).is_none(),
                "unexpected diagnostic for {line:?}"
            );
        }
    }

    #[test]
    fn notes_attach_to_previous_diagnostic() {
        let mut p = BuildLineParser::new();
        assert!(p.feed(r"C:\a\note_first.cpp(1): note: orphan").is_none());
        assert!(matches!(
            p.feed(r"C:\a\b.cpp(3): error C2660: 'f': function does not take 2 arguments"),
            Some(BuildEvent::New(_))
        ));
        assert_eq!(
            p.feed(r"C:\a\b.h(9): note: see declaration of 'f'"),
            Some(BuildEvent::Detail(
                r"C:\a\b.h(9): see declaration of 'f'".into()
            ))
        );
    }

    #[test]
    fn detects_live_coding_block() {
        assert!(is_live_coding_block(
            "Unable to build while Live Coding is active. Exit the editor and game, or press Ctrl+Alt+F11 if iterating on code in the editor or game"
        ));
    }
}

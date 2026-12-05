//! Parsing of compiler output and Unreal Engine logs into [`Diagnostic`]s,
//! plus the [`ProblemStore`] that deduplicates them for the Problems panel.

mod build;
mod store;
mod unreal_log;

pub use build::{BuildEvent, BuildLineParser, is_live_coding_block, parse_build_line};
pub use store::{AddOutcome, Problem, ProblemStore, normalize_message};
pub use unreal_log::{LogEntry, LogVerbosity, UnrealLogEvent, UnrealLogParser};

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// How bad a problem is. Ordered: `Info < Warning < Error < Crash`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Severity {
    Info,
    Warning,
    Error,
    /// Crashes, fatal errors and failed asserts (handled ensures are errors).
    Crash,
}

/// Where a problem came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ProblemSource {
    Build,
    Editor,
    Run,
}

/// Output format a command emits, used to pick a parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticFormat {
    /// MSVC, clang and MSBuild style lines (all tried).
    Compiler,
    /// Unreal Engine log lines (`LogCategory: Verbosity: message`).
    UnrealLog,
    /// No parsing.
    None,
}

/// A position in a source file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Location {
    pub file: PathBuf,
    pub line: u32,
    pub column: Option<u32>,
}

/// A single error, warning or crash, before deduplication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Diagnostic {
    pub severity: Severity,
    /// Compiler code (`C2065`, `CS0103`, `LNK2019`) when present.
    pub code: Option<String>,
    pub message: String,
    pub location: Option<Location>,
    /// Unreal log category (`LogTemp`) when the problem comes from a log.
    pub category: Option<String>,
    /// Unreal asset paths mentioned in the message (`/Game/BP/BP_Enemy`).
    pub assets: Vec<String>,
    /// Extra lines attached to the problem (call stack of an ensure, notes).
    pub details: Vec<String>,
}

impl Diagnostic {
    pub fn new(severity: Severity, message: impl Into<String>) -> Self {
        let message = message.into();
        let assets = find_asset_paths(&message);
        Self {
            severity,
            code: None,
            message,
            location: None,
            category: None,
            assets,
            details: Vec::new(),
        }
    }
}

/// Extracts Unreal asset paths such as `/Game/Characters/BP_Hero` or
/// `/MyPlugin/Maps/L_Test.L_Test` from free text.
pub fn find_asset_paths(text: &str) -> Vec<String> {
    use std::sync::OnceLock;
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(
            r#"(?:^|[\s'"(\[=])(/Game/[\w\-./]+|/[A-Z]\w*/[\w\-/]+\.[\w\-]+(?::[\w\-]+)?)"#,
        )
        .expect("valid asset regex")
    });
    let mut out: Vec<String> = re
        .captures_iter(text)
        .map(|c| {
            c[1].trim_end_matches(['.', ',', ')', ']', '\'', '"'])
                .to_string()
        })
        .filter(|p| p.starts_with("/Game/") || is_object_path(p))
        .collect();
    out.dedup();
    out
}

/// `/Mount/Dir/Name.Name` or `/Mount/Dir/Name.Name_C`: the object name repeats
/// the package name. This rules out file paths like `/Users/me/File.cpp`.
fn is_object_path(path: &str) -> bool {
    let Some((package, object)) = path.rsplit_once('.') else {
        return false;
    };
    let name = package.rsplit('/').next().unwrap_or_default();
    let object = object.split(':').next().unwrap_or_default();
    !name.is_empty() && object.starts_with(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_game_asset_paths() {
        let found = find_asset_paths(
            "Blueprint Runtime Error: Accessed None in /Game/BP/BP_Enemy.BP_Enemy_C, see '/Game/Maps/L_Arena'.",
        );
        assert_eq!(
            found,
            vec!["/Game/BP/BP_Enemy.BP_Enemy_C", "/Game/Maps/L_Arena"]
        );
    }

    #[test]
    fn finds_plugin_object_paths_but_not_file_paths() {
        assert_eq!(
            find_asset_paths("Failed to load /MyPlugin/Data/DT_Items.DT_Items"),
            vec!["/MyPlugin/Data/DT_Items.DT_Items"]
        );
        assert!(find_asset_paths("see /home/user/project/file.cpp").is_empty());
        assert!(find_asset_paths("see /Users/me/Project/Source/Hero.cpp").is_empty());
    }

    #[test]
    fn severity_is_ordered() {
        assert!(Severity::Crash > Severity::Error);
        assert!(Severity::Error > Severity::Warning);
        assert!(Severity::Warning > Severity::Info);
    }
}

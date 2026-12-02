//! Unreal Engine log lines: `[timestamp][frame]Category: Verbosity: message`.
//!
//! Ensures and critical errors span many lines (a marker, the message, then the
//! call stack); they are folded into a single [`Diagnostic`] with details.
//! A handled ensure does not stop the editor: it is an [`Severity::Error`] in
//! the [`ENSURE_CATEGORY`] category, not a crash.

use crate::{BuildEvent, Diagnostic, Location, Severity};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LogVerbosity {
    VeryVerbose,
    Verbose,
    Log,
    Display,
    Warning,
    Error,
    Fatal,
}

impl LogVerbosity {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "Fatal" => Self::Fatal,
            "Error" => Self::Error,
            "Warning" => Self::Warning,
            "Display" => Self::Display,
            "Log" => Self::Log,
            "Verbose" => Self::Verbose,
            "VeryVerbose" => Self::VeryVerbose,
            _ => return None,
        })
    }
}

/// One parsed log line, as shown in the Editor log tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp: Option<String>,
    pub category: Option<String>,
    pub verbosity: LogVerbosity,
    pub message: String,
}

/// Output of [`UnrealLogParser::feed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnrealLogEvent {
    pub entry: LogEntry,
    /// `true` on the `Log file open, ...` line that starts a session.
    pub session_start: bool,
    pub problem: Option<BuildEvent>,
}

struct Patterns {
    line: Regex,
    file_line: Regex,
}

fn patterns() -> &'static Patterns {
    static P: OnceLock<Patterns> = OnceLock::new();
    P.get_or_init(|| Patterns {
        line: Regex::new(
            r"^(?:\[(?P<ts>[\d.\-:]+)\]\[\s*\d+\])?(?:(?P<cat>[A-Za-z]\w*): (?:(?P<verb>Fatal|Error|Warning|Display|Log|Verbose|VeryVerbose):(?: |$))?)?(?P<msg>.*)$",
        )
        .expect("log line regex"),
        file_line: Regex::new(r"\s*\[File:\s*(?P<file>[^\]]+)\]\s*\[Line:\s*(?P<line>\d+)\]")
            .expect("file/line regex"),
    })
}

/// Problem category given to handled ensures, so they can be filtered.
pub const ENSURE_CATEGORY: &str = "Ensure";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    Ensure,
    Crash,
}

#[derive(Debug)]
enum Group {
    /// Marker seen, waiting for the first message line.
    Pending {
        category: Option<String>,
        block: Block,
    },
    /// Diagnostic emitted; following lines are details.
    Open { category: Option<String> },
}

/// Stateful Unreal log parser.
#[derive(Debug, Default)]
pub struct UnrealLogParser {
    group: Option<Group>,
}

impl UnrealLogParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, raw: &str) -> UnrealLogEvent {
        let raw = raw
            .trim_start_matches('\u{feff}')
            .trim_end_matches(['\r', '\n']);
        let c = patterns()
            .line
            .captures(raw)
            .expect("log regex matches any line");
        let category = c.name("cat").map(|m| m.as_str().to_string());
        let explicit = c.name("verb").and_then(|m| LogVerbosity::parse(m.as_str()));
        let verbosity = explicit.unwrap_or(LogVerbosity::Log);
        let message = c["msg"].to_string();
        let entry = LogEntry {
            timestamp: c.name("ts").map(|m| m.as_str().to_string()),
            category: category.clone(),
            verbosity,
            message: message.clone(),
        };
        let session_start = category.is_none() && message.starts_with("Log file open,");
        if session_start {
            self.group = None;
        }
        let problem = self.problem(&category, explicit, &message);
        UnrealLogEvent {
            entry,
            session_start,
            problem,
        }
    }

    fn problem(
        &mut self,
        category: &Option<String>,
        verbosity: Option<LogVerbosity>,
        message: &str,
    ) -> Option<BuildEvent> {
        let trimmed = message.trim();
        let marker = match trimmed {
            "=== Handled ensure: ===" => Some(Block::Ensure),
            "=== Critical error: ===" => Some(Block::Crash),
            _ => None,
        };
        if let Some(block) = marker {
            self.group = Some(Group::Pending {
                category: category.clone(),
                block,
            });
            return None;
        }

        // Inside an ensure / critical error block: same category at Error, or
        // bare lines (raw call stack lines without a category).
        if let Some(group) = &self.group {
            let group_cat = match group {
                Group::Pending { category, .. } | Group::Open { category } => category,
            };
            let continues = (category == group_cat && verbosity == Some(LogVerbosity::Error))
                || (category.is_none() && !trimmed.is_empty() && !is_ordinary_start(trimmed));
            if continues {
                return match group {
                    Group::Pending { .. } if trimmed.is_empty() => None,
                    Group::Pending { category, block } => {
                        let d = block_diagnostic(*block, trimmed, category.clone());
                        self.group = Some(Group::Open {
                            category: category.clone(),
                        });
                        Some(BuildEvent::New(d))
                    }
                    Group::Open { .. } if trimmed.is_empty() || trimmed == "Stack:" => None,
                    Group::Open { .. } => Some(BuildEvent::Detail(trimmed.to_string())),
                };
            }
            self.group = None;
        }

        // A crash or ensure line printed without a marker (e.g. plain `Assertion failed:`).
        if let Some(block) = block_text(trimmed) {
            let d = block_diagnostic(block, trimmed, category.clone());
            self.group = Some(Group::Open {
                category: category.clone(),
            });
            return Some(BuildEvent::New(d));
        }

        let severity = match verbosity? {
            LogVerbosity::Fatal => Severity::Crash,
            LogVerbosity::Error => Severity::Error,
            LogVerbosity::Warning => Severity::Warning,
            _ => return None,
        };
        let mut d = Diagnostic::new(severity, trimmed);
        d.category = category.clone();
        extract_location(&mut d);
        Some(BuildEvent::New(d))
    }
}

fn block_text(s: &str) -> Option<Block> {
    if s.starts_with("Ensure condition failed:") {
        Some(Block::Ensure)
    } else if s.starts_with("Assertion failed:")
        || s.starts_with("Fatal error:")
        || s.starts_with("Unhandled Exception:")
    {
        Some(Block::Crash)
    } else {
        None
    }
}

/// Lines without a category that clearly start something new.
fn is_ordinary_start(s: &str) -> bool {
    s.starts_with("Log file")
}

fn block_diagnostic(block: Block, message: &str, category: Option<String>) -> Diagnostic {
    let (severity, category) = match block {
        Block::Ensure => (Severity::Error, Some(ENSURE_CATEGORY.to_string())),
        Block::Crash => (Severity::Crash, category),
    };
    let mut d = Diagnostic::new(severity, message);
    d.category = category;
    extract_location(&mut d);
    d
}

/// Moves `[File:path] [Line: n]` out of the message into `location`.
fn extract_location(d: &mut Diagnostic) {
    let re = &patterns().file_line;
    if let Some(c) = re.captures(&d.message) {
        d.location = Some(Location {
            file: PathBuf::from(c["file"].trim()),
            line: c["line"].parse().unwrap_or(0),
            column: None,
        });
        d.message = re.replace(&d.message, "").trim().to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_all(lines: &str) -> (Vec<UnrealLogEvent>, Vec<Diagnostic>) {
        let mut p = UnrealLogParser::new();
        let events: Vec<_> = lines.lines().map(|l| p.feed(l)).collect();
        let mut problems: Vec<Diagnostic> = Vec::new();
        for e in &events {
            match &e.problem {
                Some(BuildEvent::New(d)) => problems.push(d.clone()),
                Some(BuildEvent::Detail(s)) => problems.last_mut().unwrap().details.push(s.clone()),
                None => {}
            }
        }
        (events, problems)
    }

    #[test]
    fn parses_timestamp_category_and_verbosity() {
        let mut p = UnrealLogParser::new();
        let e = p.feed("[2026.10.19-21.57.42:049][174]LogUIActionRouter: Error: Using CommonUI without a CommonGameViewportClient");
        assert_eq!(
            e.entry.timestamp.as_deref(),
            Some("2026.10.19-21.57.42:049")
        );
        assert_eq!(e.entry.category.as_deref(), Some("LogUIActionRouter"));
        assert_eq!(e.entry.verbosity, LogVerbosity::Error);
        let Some(BuildEvent::New(d)) = e.problem else {
            panic!()
        };
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.category.as_deref(), Some("LogUIActionRouter"));
    }

    #[test]
    fn early_lines_without_timestamp_or_verbosity() {
        let mut p = UnrealLogParser::new();
        let e = p.feed("LogWindows: Failed to load 'aqProf.dll' (GetLastError=126)");
        assert_eq!(e.entry.category.as_deref(), Some("LogWindows"));
        assert_eq!(e.entry.verbosity, LogVerbosity::Log);
        assert!(e.problem.is_none());
    }

    #[test]
    fn session_start_line_with_bom() {
        let mut p = UnrealLogParser::new();
        let e = p.feed("\u{feff}Log file open, 10/19/26 23:30:28");
        assert!(e.session_start);
        assert!(e.entry.category.is_none());
    }

    #[test]
    fn warning_and_display() {
        let (_, problems) = feed_all(
            "[2026.10.19-21.57.42:049][174]LogBlueprint: Warning: Node X is deprecated\n\
             [2026.10.19-21.57.42:050][174]LogInit: Display: Engine is initialized.",
        );
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Warning);
    }

    #[test]
    fn folds_handled_ensure_with_callstack() {
        let log = r"[2026.11.07-22.10.01:100][512]LogOutputDevice: Warning: Script Stack (0 frames) :
[2026.11.07-22.10.01:101][512]LogOutputDevice: Error: === Handled ensure: ===
[2026.11.07-22.10.01:101][512]LogOutputDevice: Error:
[2026.11.07-22.10.01:101][512]LogOutputDevice: Error: Ensure condition failed: Health > 0  [File:C:\Projects\SpaceL\Source\SpaceL\Ship.cpp] [Line: 87]
[2026.11.07-22.10.01:101][512]LogOutputDevice: Error: Ship has no health
[2026.11.07-22.10.01:101][512]LogOutputDevice: Error: Stack:
[2026.11.07-22.10.01:101][512]LogOutputDevice: Error: [Callstack] 0x00007ffb1c2d3e4f UnrealEditor-SpaceL.dll!AShip::Tick() [C:\Projects\SpaceL\Source\SpaceL\Ship.cpp:87]
[2026.11.07-22.10.01:101][512]LogOutputDevice: Error: [Callstack] 0x00007ffb3a1b2c3d UnrealEditor-Engine.dll!UnknownFunction []
[2026.11.07-22.10.01:150][512]LogStats:             SubmitErrorReport -  0.000 s
[2026.11.07-22.10.01:200][513]LogTemp: Display: after";
        let (_, problems) = feed_all(log);
        assert!(problems.iter().all(|d| d.severity != Severity::Crash));
        let ensures: Vec<_> = problems
            .iter()
            .filter(|d| d.category.as_deref() == Some(ENSURE_CATEGORY))
            .collect();
        assert_eq!(ensures.len(), 1, "{problems:#?}");
        let d = ensures[0];
        assert_eq!(d.severity, Severity::Error);
        assert_eq!(d.message, "Ensure condition failed: Health > 0");
        let loc = d.location.as_ref().unwrap();
        assert_eq!(
            loc.file,
            PathBuf::from(r"C:\Projects\SpaceL\Source\SpaceL\Ship.cpp")
        );
        assert_eq!(loc.line, 87);
        assert_eq!(d.details.len(), 3);
        assert_eq!(d.details[0], "Ship has no health");
        assert!(d.details[1].starts_with("[Callstack]"));
        // The "Script Stack" warning is reported as a normal warning; nothing else.
        assert_eq!(problems.len(), 2);
    }

    #[test]
    fn folds_critical_error_assertion() {
        let log = r"[2026.11.07-22.12.00:000][700]LogWindows: Error: === Critical error: ===
[2026.11.07-22.12.00:000][700]LogWindows: Error:
[2026.11.07-22.12.00:000][700]LogWindows: Error: Assertion failed: Index >= 0 [File:D:\Engine\Source\Runtime\Core\Public\Containers\Array.h] [Line: 771]
[2026.11.07-22.12.00:000][700]LogWindows: Error: Array index out of bounds: -1 into an array of size 0
[2026.11.07-22.12.00:000][700]LogWindows: Error:
[2026.11.07-22.12.00:000][700]LogWindows: Error: [Callstack] 0x00007ffb1c2d3e4f UnrealEditor-Core.dll!UnknownFunction []
[2026.11.07-22.12.00:100][700]LogExit: Executing StaticShutdownAfterError";
        let (_, problems) = feed_all(log);
        assert_eq!(problems.len(), 1, "{problems:#?}");
        let d = &problems[0];
        assert_eq!(d.severity, Severity::Crash);
        assert_eq!(d.message, "Assertion failed: Index >= 0");
        assert_eq!(d.category.as_deref(), Some("LogWindows"));
        assert_eq!(d.details.len(), 2);
    }

    #[test]
    fn bare_ensure_line_is_an_error() {
        let (_, problems) = feed_all(
            r"[2026.11.07-22.12.00:000][700]LogOutputDevice: Warning: Ensure condition failed: Ok [File:C:\A.cpp] [Line: 3]",
        );
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].severity, Severity::Error);
        assert_eq!(problems[0].category.as_deref(), Some(ENSURE_CATEGORY));
    }

    #[test]
    fn fatal_verbosity_is_a_crash() {
        let (_, problems) = feed_all("[2026.11.07-22.12.00:000][700]LogCore: Fatal: Out of memory");
        assert_eq!(problems[0].severity, Severity::Crash);
    }

    #[test]
    fn blueprint_runtime_error_keeps_asset_path() {
        let (_, problems) = feed_all(
            "[2026.11.07-22.12.00:000][700]LogScript: Warning: Accessed None trying to read property Target in /Game/BP/BP_Enemy.BP_Enemy_C",
        );
        assert_eq!(problems[0].assets, vec!["/Game/BP/BP_Enemy.BP_Enemy_C"]);
    }

    #[test]
    fn parses_real_log_fixture_without_panicking() {
        let text = include_str!("../tests/fixtures/editor-session.log");
        let (events, problems) = feed_all(text);
        assert!(events[0].session_start);
        assert!(
            problems
                .iter()
                .any(|d| d.category.as_deref() == Some("LogUIActionRouter"))
        );
        assert!(problems.iter().all(|d| d.severity != Severity::Crash));
    }
}

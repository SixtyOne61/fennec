//! `editor_log`: the end of the editor log file on disk
//! (`Saved/Logs/<Project>.log`), parsed and filtered with the parser of the
//! Editor log pane. Read on each call: nothing is kept in memory.

use fennec_diagnostics::{LogVerbosity, UnrealLogParser};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// Bytes read from the end of the log at most. An editor log of a long
/// session reaches hundreds of MB; the last lines are what an agent wants.
pub const SCAN_BYTES: u64 = 16 * 1024 * 1024;

/// Filters of `editor_log`.
#[derive(Debug, Clone, Default)]
pub struct LogQuery {
    pub tail: usize,
    pub min_level: Option<LogVerbosity>,
    /// Log category, case-insensitive (`LogTemp`).
    pub category: Option<String>,
    /// Text the line must contain, case-insensitive.
    pub contains: Option<String>,
}

/// What [`read`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogTail {
    /// Matching lines, oldest first, at most `tail`.
    pub lines: Vec<String>,
    /// Matching lines in the part read (before keeping `tail`).
    pub matched: usize,
    /// Size of the file, and whether only its end was read.
    pub size: u64,
    pub partial: bool,
}

/// `warning`, `Error`, `veryverbose`...
pub fn parse_level(s: &str) -> Option<LogVerbosity> {
    Some(match s.to_ascii_lowercase().as_str() {
        "veryverbose" | "very_verbose" => LogVerbosity::VeryVerbose,
        "verbose" => LogVerbosity::Verbose,
        "log" => LogVerbosity::Log,
        "display" => LogVerbosity::Display,
        "warning" => LogVerbosity::Warning,
        "error" => LogVerbosity::Error,
        "fatal" => LogVerbosity::Fatal,
        _ => return None,
    })
}

/// Reads the end of the log at `path` and keeps the lines matching `query`.
pub fn read(path: &Path, query: &LogQuery) -> io::Result<LogTail> {
    read_with_limit(path, query, SCAN_BYTES)
}

fn read_with_limit(path: &Path, query: &LogQuery, limit: u64) -> io::Result<LogTail> {
    // Opened with read/write/delete sharing (std's default on Windows): the
    // editor keeps writing it.
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let start = size.saturating_sub(limit);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::with_capacity((size - start) as usize);
    file.take(limit).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines();
    if start > 0 {
        // The first line is cut.
        lines.next();
    }
    let category = query.category.as_deref().map(str::to_lowercase);
    let contains = query.contains.as_deref().map(str::to_lowercase);
    let mut parser = UnrealLogParser::new();
    let mut kept = std::collections::VecDeque::new();
    let mut matched = 0;
    for raw in lines {
        let ev = parser.feed(raw);
        if query.min_level.is_some_and(|min| ev.entry.verbosity < min) {
            continue;
        }
        if let Some(c) = &category
            && ev.entry.category.as_deref().map(str::to_lowercase).as_ref() != Some(c)
        {
            continue;
        }
        if let Some(c) = &contains
            && !raw.to_lowercase().contains(c.as_str())
        {
            continue;
        }
        matched += 1;
        if kept.len() == query.tail.max(1) {
            kept.pop_front();
        }
        kept.push_back(raw.trim_end_matches('\r').to_string());
    }
    Ok(LogTail {
        lines: kept.into(),
        matched,
        size,
        partial: start > 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
Log file open, 12/04/26 10:00:00
[2026.12.04-10.00.01:000][  0]LogInit: Display: Engine started
[2026.12.04-10.00.02:000][  1]LogTemp: Warning: Health is low
[2026.12.04-10.00.03:000][  2]LogTemp: Error: Accessed None trying to read Health
[2026.12.04-10.00.04:000][  3]LogBlueprint: Verbose: compiled BP_Hero
[2026.12.04-10.00.05:000][  4]LogTemp: Log: tick
";

    fn write(text: &str) -> tempfile::NamedTempFile {
        let f = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(f.path(), text).unwrap();
        f
    }

    #[test]
    fn tail_and_filters() {
        let f = write(LOG);
        let all = read(
            f.path(),
            &LogQuery {
                tail: 200,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(all.lines.len(), 6);
        assert!(!all.partial);

        let last = read(
            f.path(),
            &LogQuery {
                tail: 2,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(last.matched, 6);
        assert!(last.lines[1].ends_with("tick"));

        let warnings = LogQuery {
            tail: 200,
            min_level: parse_level("Warning"),
            ..Default::default()
        };
        let w = read(f.path(), &warnings).unwrap();
        assert_eq!(w.lines.len(), 2);
        assert!(w.lines[1].contains("Accessed None"));

        let temp = LogQuery {
            tail: 200,
            category: Some("logtemp".into()),
            contains: Some("HEALTH".into()),
            ..Default::default()
        };
        assert_eq!(read(f.path(), &temp).unwrap().lines.len(), 2);
    }

    #[test]
    fn reads_only_the_end_of_a_big_log() {
        let f = write(LOG);
        let r = read_with_limit(
            f.path(),
            &LogQuery {
                tail: 200,
                ..Default::default()
            },
            100,
        )
        .unwrap();
        assert!(r.partial);
        assert!(r.lines.len() < 6);
        assert!(r.lines.last().unwrap().ends_with("tick"));
    }

    #[test]
    fn levels() {
        assert_eq!(parse_level("veryverbose"), Some(LogVerbosity::VeryVerbose));
        assert_eq!(parse_level("ERROR"), Some(LogVerbosity::Error));
        assert_eq!(parse_level("loud"), None);
    }
}

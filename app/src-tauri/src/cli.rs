//! Command line: `fennec <path>`, `fennec <file>:<line>[:<column>]`,
//! `fennec <file> --line <n> [--column <n>]`.

use fennec_core::{ProjectProvider, find_project_dir, resolve_open_path};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What the command line asks to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    /// From 1.
    pub line: Option<u32>,
    /// From 1.
    pub column: Option<u32>,
}

/// A file to show in the viewer once the project is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Goto {
    pub path: PathBuf,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

/// What to do with a `Target`: the path the window opens (a project or a
/// folder), then optionally a file to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub open: PathBuf,
    pub goto: Option<Goto>,
}

fn number(s: &str) -> Option<u32> {
    s.parse().ok().filter(|n| *n > 0)
}

/// Splits a trailing `:<line>` or `:<line>:<column>`; a drive letter (`C:`) is
/// never taken for a number.
fn split_position(raw: &str) -> (&str, Option<u32>, Option<u32>) {
    let tail = |s: &str| -> Option<(usize, u32)> {
        let (head, n) = s.rsplit_once(':')?;
        if head.len() > 1 && n.bytes().all(|b| b.is_ascii_digit()) {
            number(n).map(|n| (head.len(), n))
        } else {
            None
        }
    };
    let Some((len, last)) = tail(raw) else {
        return (raw, None, None);
    };
    match tail(&raw[..len]) {
        Some((len2, line)) => (&raw[..len2], Some(line), Some(last)),
        None => (&raw[..len], Some(last), None),
    }
}

/// Reads the arguments (the first one is the program). `exists` tells whether
/// a path exists: a path that exists as written wins over a `:<n>` reading.
pub fn parse_args(args: &[String], cwd: &Path, exists: impl Fn(&Path) -> bool) -> Option<Target> {
    let mut raw = None;
    let (mut line, mut column) = (None, None);
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "--line" {
            line = it.next().and_then(|v| number(v));
        } else if a == "--column" {
            column = it.next().and_then(|v| number(v));
        } else if let Some(v) = a.strip_prefix("--line=") {
            line = number(v);
        } else if let Some(v) = a.strip_prefix("--column=") {
            column = number(v);
        } else if !a.starts_with('-') && raw.is_none() {
            raw = Some(a.trim_matches('"'));
        }
    }
    let raw = raw?;
    let absolute = |s: &str| {
        let p = PathBuf::from(s);
        if p.is_absolute() { p } else { cwd.join(p) }
    };
    let whole = absolute(raw);
    if line.is_some() || column.is_some() || exists(&whole) {
        return Some(Target {
            path: whole,
            line,
            column,
        });
    }
    let (head, l, c) = split_position(raw);
    Some(Target {
        path: absolute(head),
        line: l,
        column: c,
    })
}

/// `parse_args` against the real file system.
pub fn parse_system_args(args: &[String], cwd: &Path) -> Option<Target> {
    parse_args(args, cwd, Path::exists)
}

/// A file that is not a project file is shown in the viewer, in the project
/// found above it (or its folder, as a plain folder). Anything else is opened
/// as before.
pub fn plan(target: Target, providers: &[Arc<dyn ProjectProvider>]) -> Plan {
    let is_viewable = target.path.is_file() && resolve_open_path(&target.path, providers).is_err();
    if !is_viewable {
        return Plan {
            open: target.path,
            goto: None,
        };
    }
    let open = find_project_dir(&target.path, providers)
        .or_else(|| target.path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| target.path.clone());
    Plan {
        open,
        goto: Some(Goto {
            path: target.path,
            line: target.line,
            column: target.column,
        }),
    }
}

fn norm(p: &Path) -> String {
    p.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

/// The window whose project root holds `file` (the deepest root when several do).
pub fn window_for_file(roots: &[(String, PathBuf)], file: &Path) -> Option<String> {
    let file = norm(file);
    roots
        .iter()
        .filter_map(|(label, root)| {
            let r = norm(root);
            file.strip_prefix(&r)
                .is_some_and(|rest| rest.starts_with('/'))
                .then_some((r.len(), label))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, label)| label.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        std::iter::once("fennec")
            .chain(a.iter().copied())
            .map(String::from)
            .collect()
    }

    fn parse(a: &[&str]) -> Option<Target> {
        parse_args(&args(a), Path::new("/work"), |_| false)
    }

    fn t(path: &str, line: Option<u32>, column: Option<u32>) -> Option<Target> {
        Some(Target {
            path: PathBuf::from(path),
            line,
            column,
        })
    }

    #[test]
    fn plain_path_skips_flags_and_resolves_relative() {
        assert_eq!(parse(&["--flag", "Game"]), t("/work/Game", None, None));
        assert_eq!(parse(&[]), None);
    }

    #[test]
    fn line_and_column_suffixes() {
        assert_eq!(parse(&["a.cpp:12"]), t("/work/a.cpp", Some(12), None));
        assert_eq!(parse(&["a.cpp:12:5"]), t("/work/a.cpp", Some(12), Some(5)));
        assert_eq!(parse(&["a.cpp:x"]), t("/work/a.cpp:x", None, None));
        assert_eq!(parse(&["a.cpp:0"]), t("/work/a.cpp:0", None, None));
    }

    #[test]
    fn drive_letters_and_spaces() {
        assert_eq!(
            parse(&[r"C:\My Game\a b.cpp:42"]),
            t(r"C:\My Game\a b.cpp", Some(42), None)
        );
        assert_eq!(
            parse(&[r"C:\a\b.cpp:42:7"]),
            t(r"C:\a\b.cpp", Some(42), Some(7))
        );
        assert_eq!(parse(&[r"C:\a\b.cpp"]), t(r"C:\a\b.cpp", None, None));
        // A bare drive letter is not a line.
        assert_eq!(parse(&["C:5"]).unwrap().line, None);
        assert_eq!(
            parse(&[r#""C:\a b\c.cpp:3""#]),
            t(r"C:\a b\c.cpp", Some(3), None)
        );
    }

    #[test]
    fn line_flag() {
        assert_eq!(
            parse(&["a.cpp", "--line", "9"]),
            t("/work/a.cpp", Some(9), None)
        );
        assert_eq!(
            parse(&["--line=9", "--column", "2", "a.cpp"]),
            t("/work/a.cpp", Some(9), Some(2))
        );
        // The flag's value is not the path.
        assert_eq!(parse(&["--line", "9"]), None);
        // An explicit flag wins over a suffix, which then stays in the name.
        assert_eq!(
            parse(&["a.cpp:3", "--line", "9"]),
            t("/work/a.cpp:3", Some(9), None)
        );
    }

    #[test]
    fn existing_path_wins_over_a_line_reading() {
        let a = args(&["a.cpp:12"]);
        let got = parse_args(&a, Path::new("/work"), |p| p == Path::new("/work/a.cpp:12"));
        assert_eq!(got, t("/work/a.cpp:12", None, None));
    }

    #[test]
    fn routes_to_the_window_holding_the_file() {
        let roots = vec![
            ("w1".to_string(), PathBuf::from(r"C:\Proj\Game")),
            ("w2".to_string(), PathBuf::from(r"C:\Proj\Game\Plugins\P")),
            ("w3".to_string(), PathBuf::from(r"C:\Other")),
        ];
        let at = |f: &str| window_for_file(&roots, Path::new(f));
        assert_eq!(at(r"c:\proj\game\Source\a.cpp"), Some("w1".into()));
        assert_eq!(at(r"C:\Proj\Game\Plugins\P\Source\b.h"), Some("w2".into()));
        assert_eq!(at(r"C:\Proj\GameOther\a.cpp"), None);
        assert_eq!(at(r"D:\x.cpp"), None);
    }
}

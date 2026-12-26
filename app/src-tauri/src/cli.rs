//! Command line: `fennec <path>`, `fennec <file>:<line>[:<column>]`,
//! `fennec <file> --line <n> [--column <n>]`.

use fennec_core::{ProjectProvider, find_project_dir, resolve_open_path};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A path of the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    /// From 1.
    pub line: Option<u32>,
    /// From 1.
    pub column: Option<u32>,
}

/// What the command line asks to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// `--project`: the project that shows the files, wherever they are.
    pub project: Option<PathBuf>,
    pub targets: Vec<Target>,
}

/// A file to show in the viewer once the project is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Goto {
    pub path: PathBuf,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

/// What to do with a `Request`: the path the window opens (a project or a
/// folder), then the files to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub open: PathBuf,
    /// `open` was asked for, not guessed from the files: they are shown in
    /// its window, even from outside its folder (the engine's headers).
    pub explicit: bool,
    pub gotos: Vec<Goto>,
}

fn number(s: &str) -> Option<u32> {
    s.parse().ok().filter(|n| *n > 0)
}

/// Splits a trailing `:<line>` or `:<line>:<column>`; a drive letter (`C:`) is
/// never taken for a number. A column 0 (Unreal's "none") is no column.
fn split_position(raw: &str) -> (&str, Option<u32>, Option<u32>) {
    let tail = |s: &str| -> Option<(usize, u32)> {
        let (head, n) = s.rsplit_once(':')?;
        if head.len() > 1 && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) {
            n.parse().ok().map(|n| (head.len(), n))
        } else {
            None
        }
    };
    let Some((len, last)) = tail(raw) else {
        return (raw, None, None);
    };
    match tail(&raw[..len]) {
        Some((len2, line)) if line > 0 => (&raw[..len2], Some(line), Some(last).filter(|n| *n > 0)),
        _ if last > 0 => (&raw[..len], Some(last), None),
        _ => (raw, None, None),
    }
}

/// Reads the arguments (the first one is the program). `exists` tells whether
/// a path exists: a path that exists as written wins over a `:<n>` reading.
/// `--line` and `--column` are for the first path.
pub fn parse_args(args: &[String], cwd: &Path, exists: impl Fn(&Path) -> bool) -> Option<Request> {
    let mut raws = Vec::new();
    let mut project = None;
    let (mut line, mut column) = (None, None);
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "--line" {
            line = it.next().and_then(|v| number(v));
        } else if a == "--column" {
            column = it.next().and_then(|v| number(v));
        } else if a == "--project" {
            project = it.next().map(String::as_str);
        } else if let Some(v) = a.strip_prefix("--line=") {
            line = number(v);
        } else if let Some(v) = a.strip_prefix("--column=") {
            column = number(v);
        } else if let Some(v) = a.strip_prefix("--project=") {
            project = Some(v);
        } else if !a.starts_with('-') {
            raws.push(a.trim_matches('"'));
        }
    }
    // Rebuilt from its components: one kind of separator.
    let absolute = |s: &str| -> PathBuf {
        let p = PathBuf::from(s);
        let p = if p.is_absolute() { p } else { cwd.join(p) };
        p.components().collect()
    };
    let project = project
        .map(|p| absolute(p.trim_matches('"')))
        .filter(|p| exists(p));
    let targets: Vec<Target> = raws
        .iter()
        .enumerate()
        .map(|(i, raw)| {
            let whole = absolute(raw);
            let (line, column) = if i == 0 { (line, column) } else { (None, None) };
            if line.is_some() || column.is_some() || exists(&whole) {
                return Target {
                    path: whole,
                    line,
                    column,
                };
            }
            let (head, line, column) = split_position(raw);
            Target {
                path: absolute(head),
                line,
                column,
            }
        })
        .collect();
    (project.is_some() || !targets.is_empty()).then_some(Request { project, targets })
}

/// `parse_args` against the real file system.
pub fn parse_system_args(args: &[String], cwd: &Path) -> Option<Request> {
    parse_args(args, cwd, Path::exists)
}

/// Files that are not project files are shown in the viewer: in the project
/// asked for (`--project`, or a project or folder among the paths), else in
/// the one found above the first file (or its folder, as a plain folder).
pub fn plan(request: Request, providers: &[Arc<dyn ProjectProvider>]) -> Option<Plan> {
    let mut asked = request.project;
    let mut gotos = Vec::new();
    for t in request.targets {
        if t.path.is_file() && resolve_open_path(&t.path, providers).is_err() {
            gotos.push(Goto {
                path: t.path,
                line: t.line,
                column: t.column,
            });
        } else if asked.is_none() {
            asked = Some(t.path);
        }
    }
    if let Some(open) = asked {
        return Some(Plan {
            open,
            explicit: true,
            gotos,
        });
    }
    let first = &gotos.first()?.path;
    let open = find_project_dir(first, providers)
        .or_else(|| first.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| first.clone());
    Some(Plan {
        open,
        explicit: false,
        gotos,
    })
}

/// The folder a window shows when it opens `path` (a project file or a folder).
pub fn root_of(path: &Path) -> PathBuf {
    if path.is_file() {
        path.parent().unwrap_or(path).to_path_buf()
    } else {
        path.to_path_buf()
    }
}

/// The window that shows the folder `root`.
pub fn window_for_root(roots: &[(String, PathBuf)], root: &Path) -> Option<String> {
    let root = norm(root);
    roots
        .iter()
        .find(|(_, r)| norm(r) == root)
        .map(|(label, _)| label.clone())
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

    /// The first path of the command line.
    fn parse(a: &[&str]) -> Option<Target> {
        parse_args(&args(a), Path::new("/work"), |_| false)?
            .targets
            .into_iter()
            .next()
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
        // Unreal gives a column 0 when it knows none.
        assert_eq!(parse(&["a.cpp:12:0"]), t("/work/a.cpp", Some(12), None));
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
        assert_eq!(
            got.unwrap().targets,
            vec![t("/work/a.cpp:12", None, None).unwrap()]
        );
    }

    #[test]
    fn a_project_and_several_files() {
        let a = args(&["--project", "G/G.uproject", "--line", "3", "a.h", "b.cpp:7"]);
        let got = parse_args(&a, Path::new("/work"), |p| p.ends_with("G.uproject")).unwrap();
        assert_eq!(got.project, Some(PathBuf::from("/work/G/G.uproject")));
        assert_eq!(
            got.targets,
            vec![
                t("/work/a.h", Some(3), None).unwrap(),
                t("/work/b.cpp", Some(7), None).unwrap()
            ]
        );
        // A project that is gone is ignored: the file still opens.
        let got = parse_args(&a, Path::new("/work"), |_| false).unwrap();
        assert_eq!((got.project, got.targets.len()), (None, 2));
    }

    #[test]
    fn plans_an_outside_file_in_the_project_asked_for() {
        let providers: Vec<Arc<dyn ProjectProvider>> =
            fennec_core::Module::project_providers(&fennec_unreal::UnrealModule::default());
        let t = tempfile::tempdir().unwrap();
        let uproject = t.path().join("Game/G.uproject");
        let engine = t.path().join("Engine/Actor.h");
        for f in [&uproject, &engine] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "").unwrap();
        }
        let file = |p: &Path| Target {
            path: p.to_path_buf(),
            line: Some(4),
            column: None,
        };
        let asked = plan(
            Request {
                project: Some(uproject.clone()),
                targets: vec![file(&engine)],
            },
            &providers,
        )
        .unwrap();
        assert_eq!((&asked.open, asked.explicit), (&uproject, true));
        assert_eq!(asked.gotos[0].path, engine);
        assert_eq!(root_of(&asked.open), t.path().join("Game"));
        // Without it, the file's own folder.
        let guessed = plan(
            Request {
                project: None,
                targets: vec![file(&engine)],
            },
            &providers,
        )
        .unwrap();
        assert_eq!(
            (guessed.open, guessed.explicit),
            (t.path().join("Engine"), false)
        );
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

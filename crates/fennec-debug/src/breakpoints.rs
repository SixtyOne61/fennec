//! The breakpoints of a window, by file: the only thing the `debug` module
//! holds while no session runs. During a session, each one also has the
//! host's id and whether it is bound.
//!
//! They are saved per project as `path -> lines`, the path relative to the
//! project root (`/`-separated) or, for an engine file, to the folder that
//! contains `Engine/` (so it reads `Engine/...`).

use crate::paths;
use crate::session::BreakpointState;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// Extensions of the files a breakpoint can be set in.
pub const SOURCE_EXTENSIONS: [&str; 4] = ["cpp", "h", "hpp", "inl"];

/// Breakpoints as saved in the project state: relative path, lines.
pub type Saved = BTreeMap<String, Vec<u32>>;

/// A C++ file a breakpoint can be set in (by its extension).
pub fn is_source_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SOURCE_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// The parts of a path, `/` and `\` alike, without `\\?\`, empty and `.`
/// parts.
fn parts(path: &Path) -> Vec<String> {
    let s = path.to_string_lossy().replace('/', "\\");
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    s.split('\\')
        .filter(|p| !p.is_empty() && *p != ".")
        .map(str::to_string)
        .collect()
}

/// `file` relative to `base` (`/`-separated, case kept), when it is under it.
fn relative(file: &Path, base: &Path) -> Option<String> {
    let (f, b) = (parts(file), parts(base));
    let under = f.len() > b.len()
        && f.iter()
            .zip(&b)
            .all(|(x, y)| x.to_lowercase() == y.to_lowercase());
    under.then(|| f[b.len()..].join("/"))
}

/// How a breakpoint file is saved: relative to the project `root`, or for a
/// file of the engine, to `engine_root` (the folder that contains
/// `Engine/`). `None` for a file outside both, or not a C++ source file.
pub fn saved_path(file: &Path, root: &Path, engine_root: Option<&Path>) -> Option<String> {
    if !is_source_file(file) {
        return None;
    }
    relative(file, root).or_else(|| {
        let rel = relative(file, engine_root?)?;
        rel.to_lowercase().starts_with("engine/").then_some(rel)
    })
}

/// The file of a saved path: in the project when it is there, else in the
/// engine for an `Engine/...` path, else in the project (kept, even if it is
/// gone). `None` for an absolute path, `..` or a file that is not C++.
pub fn resolve_saved(rel: &str, root: &Path, engine_root: Option<&Path>) -> Option<PathBuf> {
    let rel_path = Path::new(rel);
    let plain = rel_path
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !plain || rel.is_empty() || !is_source_file(rel_path) {
        return None;
    }
    let join = |base: &Path| {
        rel.split(['/', '\\'])
            .filter(|p| !p.is_empty() && *p != ".")
            .fold(base.to_path_buf(), |p, c| p.join(c))
    };
    let in_project = join(root);
    if in_project.is_file() {
        return Some(in_project);
    }
    let engine = engine_root
        .filter(|_| rel.replace('\\', "/").to_lowercase().starts_with("engine/"))
        .map(join);
    Some(engine.unwrap_or(in_project))
}

/// One breakpoint of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Breakpoint {
    /// The line it was set on (from 1).
    pub line: u32,
    /// The host's id, once sent in a session.
    pub id: Option<i64>,
    /// Bound in a loaded module.
    pub verified: bool,
    /// Where the host bound it (the next line with code), when bound.
    pub bound_line: Option<u32>,
    /// Why it is not bound, as the host said.
    pub message: Option<String>,
}

impl Breakpoint {
    fn unbound(line: u32) -> Self {
        Breakpoint {
            line,
            id: None,
            verified: false,
            bound_line: None,
            message: None,
        }
    }

    fn apply(&mut self, state: &BreakpointState) {
        if state.id.is_some() {
            self.id = state.id;
        }
        self.verified = state.verified;
        self.bound_line = state.line.filter(|_| state.verified);
        self.message = state.message.clone();
    }
}

#[derive(Debug, Clone, Default)]
struct File {
    /// As the user gave it (sent to the host as is).
    path: String,
    breakpoints: Vec<Breakpoint>,
}

/// Every breakpoint, by file. Paths are compared the way the host does:
/// case-insensitive, `/` = `\`.
#[derive(Debug, Clone, Default)]
pub struct Breakpoints {
    files: BTreeMap<String, File>,
}

impl Breakpoints {
    /// Replaces the breakpoints of `path` with `lines` (sorted, once each),
    /// unbound until the host answers. No line: the file is forgotten.
    pub fn set(&mut self, path: &str, lines: &[u32]) {
        let key = paths::normalize(path);
        let mut lines: Vec<u32> = lines.iter().copied().filter(|&l| l > 0).collect();
        lines.sort_unstable();
        lines.dedup();
        if lines.is_empty() {
            self.files.remove(&key);
            return;
        }
        self.files.insert(
            key,
            File {
                path: path.to_string(),
                breakpoints: lines.into_iter().map(Breakpoint::unbound).collect(),
            },
        );
    }

    /// The breakpoints of `path` (empty when it has none).
    pub fn of(&self, path: &str) -> &[Breakpoint] {
        self.files
            .get(&paths::normalize(path))
            .map_or(&[], |f| f.breakpoints.as_slice())
    }

    /// The lines of `path` (as set).
    pub fn lines(&self, path: &str) -> Vec<u32> {
        self.of(path).iter().map(|b| b.line).collect()
    }

    /// Files with breakpoints, as given.
    pub fn files(&self) -> Vec<String> {
        self.files.values().map(|f| f.path.clone()).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn clear(&mut self) {
        self.files.clear();
    }

    /// The `setBreakpoints` arguments for `path`: every breakpoint of the
    /// file (an empty list clears them in the host).
    pub fn request(&self, path: &str) -> Value {
        let lines: Vec<Value> = self
            .of(path)
            .iter()
            .map(|b| json!({"line": b.line}))
            .collect();
        json!({"source": {"path": path}, "breakpoints": lines})
    }

    /// `asked` (a [`Breakpoints::request`]) with the image stems of the
    /// modules its file can be compiled into, in `source.adapterData`: the
    /// host then looks for the file only in those modules. No stems leaves
    /// it as is (every module is searched).
    pub fn with_image_stems(mut asked: Value, stems: &[String]) -> Value {
        if !stems.is_empty() {
            asked["source"]["adapterData"] = json!({ "modules": stems });
        }
        asked
    }

    /// One `setBreakpoints` per file, in file order: what a session starts
    /// with.
    pub fn requests(&self) -> Vec<(String, Value)> {
        self.files()
            .into_iter()
            .map(|f| {
                let r = self.request(&f);
                (f, r)
            })
            .collect()
    }

    /// The breakpoints to save for the project at `root`; files outside the
    /// project and the engine are left out.
    pub fn saved(&self, root: &Path, engine_root: Option<&Path>) -> Saved {
        self.files
            .values()
            .filter_map(|f| {
                let rel = saved_path(Path::new(&f.path), root, engine_root)?;
                Some((rel, f.breakpoints.iter().map(|b| b.line).collect()))
            })
            .collect()
    }

    /// Replaces every breakpoint with the saved ones of the project at
    /// `root` (all unbound).
    pub fn load(&mut self, saved: &Saved, root: &Path, engine_root: Option<&Path>) {
        self.files.clear();
        for (rel, lines) in saved {
            if let Some(file) = resolve_saved(rel, root, engine_root) {
                self.set(&file.to_string_lossy(), lines);
            }
        }
    }

    /// The host's answer to [`Self::request`] for `path`: one breakpoint per
    /// line asked, in order. Ignored if the file changed meanwhile.
    pub fn answered(&mut self, path: &str, asked: &Value, body: &Value) {
        let Some(file) = self.files.get_mut(&paths::normalize(path)) else {
            return;
        };
        let asked: Vec<u64> = asked
            .get("breakpoints")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|b| b["line"].as_u64()).collect())
            .unwrap_or_default();
        let current: Vec<u64> = file.breakpoints.iter().map(|b| u64::from(b.line)).collect();
        if asked != current {
            return;
        }
        let states = body
            .get("breakpoints")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for (bp, state) in file.breakpoints.iter_mut().zip(&states) {
            bp.apply(&BreakpointState::parse(state));
        }
    }

    /// A `breakpoint` event: updates the breakpoint with that id; the path
    /// of its file, if it is known.
    pub fn changed(&mut self, state: &BreakpointState) -> Option<String> {
        let id = state.id?;
        self.files.values_mut().find_map(|f| {
            let bp = f.breakpoints.iter_mut().find(|b| b.id == Some(id))?;
            bp.apply(state);
            Some(f.path.clone())
        })
    }

    /// The session ended: nothing is bound any more.
    pub fn unbind_all(&mut self) {
        for bp in self.files.values_mut().flat_map(|f| &mut f.breakpoints) {
            *bp = Breakpoint::unbound(bp.line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_sorts_dedups_and_an_empty_list_forgets_the_file() {
        let mut b = Breakpoints::default();
        b.set(r"C:\P\Source\A.cpp", &[30, 10, 30, 0]);
        let lines: Vec<u32> = b.of("c:/p/source/a.cpp").iter().map(|x| x.line).collect();
        assert_eq!(lines, [10, 30]);
        assert_eq!(b.files(), [r"C:\P\Source\A.cpp"]);
        b.set("C:/P/Source/A.cpp", &[]);
        assert!(b.is_empty());
    }

    #[test]
    fn requests_carry_the_image_stems_of_the_file() {
        let mut b = Breakpoints::default();
        b.set("C:/a.cpp", &[5]);
        let asked = Breakpoints::with_image_stems(
            b.request("C:/a.cpp"),
            &["UnrealEditor-Game".to_string()],
        );
        assert_eq!(
            asked,
            json!({"source": {"path": "C:/a.cpp", "adapterData": {"modules": ["UnrealEditor-Game"]}},
                   "breakpoints": [{"line": 5}]})
        );
        assert_eq!(
            Breakpoints::with_image_stems(b.request("C:/a.cpp"), &[]),
            b.request("C:/a.cpp")
        );
    }

    #[test]
    fn requests_carry_every_line_of_the_file() {
        let mut b = Breakpoints::default();
        b.set("C:/a.cpp", &[5, 2]);
        assert_eq!(
            b.request("C:/a.cpp"),
            json!({"source": {"path": "C:/a.cpp"}, "breakpoints": [{"line": 2}, {"line": 5}]})
        );
        assert_eq!(
            b.request("C:/none.cpp"),
            json!({"source": {"path": "C:/none.cpp"}, "breakpoints": []})
        );
    }

    #[test]
    fn the_answer_binds_in_order_then_events_follow_by_id() {
        let mut b = Breakpoints::default();
        b.set("C:/a.cpp", &[10, 20]);
        let asked = b.request("C:/a.cpp");
        b.answered(
            "C:/a.cpp",
            &asked,
            &json!({"breakpoints": [
                {"id": 1, "verified": true, "line": 11},
                {"id": 2, "verified": false, "line": 20, "message": "Not bound yet"},
            ]}),
        );
        let bps = b.of("C:/a.cpp");
        assert_eq!(
            (bps[0].id, bps[0].verified, bps[0].bound_line),
            (Some(1), true, Some(11))
        );
        assert_eq!(bps[1].message.as_deref(), Some("Not bound yet"));
        assert_eq!(bps[1].bound_line, None);

        let state = BreakpointState {
            id: Some(2),
            verified: true,
            line: Some(22),
            message: None,
        };
        assert_eq!(b.changed(&state).as_deref(), Some("C:/a.cpp"));
        assert_eq!(b.of("C:/a.cpp")[1].bound_line, Some(22));
        assert_eq!(b.of("C:/a.cpp")[1].line, 20, "the line set is kept");
        let unknown = BreakpointState {
            id: Some(99),
            ..state
        };
        assert_eq!(b.changed(&unknown), None);

        b.unbind_all();
        assert!(
            b.of("C:/a.cpp")
                .iter()
                .all(|x| !x.verified && x.id.is_none())
        );
    }

    #[test]
    fn an_answer_for_lines_changed_meanwhile_is_ignored() {
        let mut b = Breakpoints::default();
        b.set("C:/a.cpp", &[10]);
        let asked = b.request("C:/a.cpp");
        b.set("C:/a.cpp", &[10, 12]);
        b.answered(
            "C:/a.cpp",
            &asked,
            &json!({"breakpoints": [{"id": 1, "verified": true, "line": 10}]}),
        );
        assert!(b.of("C:/a.cpp").iter().all(|x| x.id.is_none()));
    }

    #[test]
    fn only_cpp_sources_take_breakpoints() {
        for f in ["A.cpp", "a.H", "b.hpp", "c.inl"] {
            assert!(is_source_file(Path::new(f)), "{f}");
        }
        for f in ["a.cs", "a.c", "Makefile", "a.cpp.txt"] {
            assert!(!is_source_file(Path::new(f)), "{f}");
        }
    }

    #[test]
    fn saved_paths_are_relative_to_the_project_or_the_engine() {
        let root = Path::new(r"C:\Projects\Game");
        let engine = Path::new(r"C:\UE_5.4");
        assert_eq!(
            saved_path(
                Path::new(r"c:\projects\game\Source\Game\Hero.cpp"),
                root,
                Some(engine)
            )
            .as_deref(),
            Some("Source/Game/Hero.cpp"),
            "case of the root ignored, case of the rest kept"
        );
        assert_eq!(
            saved_path(
                Path::new("C:/UE_5.4/Engine/Source/Runtime/Core/Public/Misc/AssertionMacros.h"),
                root,
                Some(engine)
            )
            .as_deref(),
            Some("Engine/Source/Runtime/Core/Public/Misc/AssertionMacros.h")
        );
        // Outside both, beside the engine's own folder, not C++, or no engine.
        for (file, engine) in [
            (r"D:\Other\A.cpp", Some(engine)),
            (r"C:\UE_5.4\Samples\A.cpp", Some(engine)),
            (r"C:\Projects\Game\Game.uproject", Some(engine)),
            (r"C:\UE_5.4\Engine\Source\A.cpp", None),
            (r"C:\Projects\GameTwo\A.cpp", Some(engine)),
        ] {
            assert_eq!(saved_path(Path::new(file), root, engine), None, "{file}");
        }
    }

    #[test]
    fn saved_paths_resolve_in_the_project_first_then_the_engine() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("Game");
        let engine = t.path().join("UE");
        std::fs::create_dir_all(root.join("Source")).unwrap();
        std::fs::write(root.join("Source").join("A.cpp"), "").unwrap();
        assert_eq!(
            resolve_saved("Source/A.cpp", &root, Some(&engine)),
            Some(root.join("Source").join("A.cpp"))
        );
        assert_eq!(
            resolve_saved("Engine/Source/B.h", &root, Some(&engine)),
            Some(engine.join("Engine").join("Source").join("B.h"))
        );
        assert_eq!(
            resolve_saved("Source/Gone.cpp", &root, Some(&engine)),
            Some(root.join("Source").join("Gone.cpp")),
            "a missing file keeps its breakpoints"
        );
        for bad in ["../x.cpp", "C:/x.cpp", "/x.cpp", "", "Source/A.txt"] {
            assert_eq!(resolve_saved(bad, &root, Some(&engine)), None, "{bad}");
        }
    }

    #[test]
    fn breakpoints_round_trip_through_the_saved_form() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("Game");
        let engine = t.path().join("UE");
        let mut b = Breakpoints::default();
        let a = root.join("Source").join("A.cpp");
        let e = engine.join("Engine").join("Source").join("B.h");
        b.set(&a.to_string_lossy(), &[12, 4]);
        b.set(&e.to_string_lossy(), &[7]);
        b.set(r"D:\elsewhere\C.cpp", &[1]);
        let saved = b.saved(&root, Some(&engine));
        assert_eq!(
            saved,
            Saved::from([
                ("Engine/Source/B.h".to_string(), vec![7]),
                ("Source/A.cpp".to_string(), vec![4, 12]),
            ])
        );
        let mut back = Breakpoints::default();
        back.set("C:/stale.cpp", &[1]);
        back.load(&saved, &root, Some(&engine));
        assert_eq!(back.files().len(), 2, "loading replaces what was there");
        assert_eq!(back.lines(&a.to_string_lossy()), [4, 12]);
        assert_eq!(back.lines(&e.to_string_lossy()), [7]);
        assert!(back.of(&e.to_string_lossy()).iter().all(|x| !x.verified));
        assert_eq!(back.saved(&root, Some(&engine)), saved);
    }

    #[test]
    fn a_session_starts_with_one_set_breakpoints_per_file() {
        let mut b = Breakpoints::default();
        b.set("C:/P/B.cpp", &[3]);
        b.set("C:/P/A.cpp", &[9, 1]);
        let requests = b.requests();
        assert_eq!(
            requests,
            [
                (
                    "C:/P/A.cpp".to_string(),
                    json!({"source": {"path": "C:/P/A.cpp"}, "breakpoints": [{"line": 1}, {"line": 9}]})
                ),
                (
                    "C:/P/B.cpp".to_string(),
                    json!({"source": {"path": "C:/P/B.cpp"}, "breakpoints": [{"line": 3}]})
                ),
            ]
        );
    }
}

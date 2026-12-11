//! The locals of a frame as the Debug panel shows them: values cut to a
//! readable length, values that cannot be read named for what they are
//! (never shown as errors), children read by pages, and the `.natvis` files
//! the host loads for a project.
//!
//! The host reads values through DbgEng's data model (what `dx` uses),
//! which applies natvis: see `host/model.rs`.

use serde_json::Value;
use std::path::{Path, PathBuf};

/// Longest value shown, in characters; longer ones end with "…".
pub const MAX_VALUE_CHARS: usize = 1000;

/// Children read at a time (the host's page when the client asks for none).
pub const PAGE: usize = 100;

/// `value` cut to [`MAX_VALUE_CHARS`] characters, "…" marking the cut.
pub fn cut(value: &str) -> String {
    match value.char_indices().nth(MAX_VALUE_CHARS) {
        Some((end, _)) => format!("{}…", &value[..end]),
        None => value.to_string(),
    }
}

/// A value the debugger cannot show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    /// Not in a register or in memory at this point of the code (an
    /// optimized build, or the variable is not live yet).
    OptimizedAway,
    /// Its memory cannot be read (a bad or freed pointer).
    UnreadableMemory,
    /// Anything else the engine could not evaluate.
    Other,
}

impl Unavailable {
    /// From the data model's error message.
    pub fn from_message(message: &str) -> Unavailable {
        let m = message.to_ascii_lowercase();
        if m.contains("memory") || m.contains("read") || m.contains("access") {
            Unavailable::UnreadableMemory
        } else if m.contains("unavailable") || m.contains("optimized") {
            Unavailable::OptimizedAway
        } else {
            Unavailable::Other
        }
    }

    /// The text the host gives as the value. The Debug panel translates it
    /// ([`Unavailable::from_value`]).
    pub fn text(self) -> &'static str {
        match self {
            Unavailable::OptimizedAway => "<optimized away>",
            Unavailable::UnreadableMemory => "<unreadable memory>",
            Unavailable::Other => "<unavailable>",
        }
    }

    pub fn from_value(value: &str) -> Option<Unavailable> {
        [
            Unavailable::OptimizedAway,
            Unavailable::UnreadableMemory,
            Unavailable::Other,
        ]
        .into_iter()
        .find(|u| u.text() == value)
    }
}

/// The page `[start, start + count)` a `variables` request asks for: all
/// from 0 when it gives none, never more than [`PAGE`] at once.
pub fn page(arguments: &Value) -> (usize, usize) {
    let number = |key: &str| {
        arguments
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
    };
    let start = number("start").unwrap_or(0);
    let count = match number("count") {
        Some(n) if n > 0 => n.min(PAGE),
        _ => PAGE,
    };
    (start, count)
}

/// One variable of a `variables` answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub value: String,
    pub type_name: String,
    /// The host's reference to read its children; 0: none.
    pub reference: i64,
    /// Why its value cannot be shown, if so.
    pub unavailable: Option<Unavailable>,
}

/// The variables of a `variables` answer, and whether more follow the page
/// (`more`, Fennec's host only).
pub fn variables(body: &Value) -> (Vec<Variable>, bool) {
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let list = body
        .get("variables")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|v| {
                    let value = text(v, "value");
                    Variable {
                        name: text(v, "name"),
                        unavailable: Unavailable::from_value(&value),
                        value,
                        type_name: text(v, "type"),
                        reference: v
                            .get("variablesReference")
                            .and_then(Value::as_i64)
                            .unwrap_or(0),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let more = body.get("more").and_then(Value::as_bool).unwrap_or(false);
    (list, more)
}

/// Folders never searched for `.natvis` files: build products and assets.
const SKIPPED_FOLDERS: [&str; 6] = [
    "Intermediate",
    "Binaries",
    "Saved",
    "Content",
    "DerivedDataCache",
    "node_modules",
];

/// The `.natvis` files the host loads for an Unreal project: the engine's
/// `Unreal.natvis` (when there), the project's own under `Source/` and
/// `Plugins/`, then `extra` (as given: the host says which it could not
/// load). Each file once.
pub fn natvis_files(project: &Path, engine: Option<&Path>, extra: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Some(engine) = engine {
        let unreal = engine.join(r"Engine\Extras\VisualStudioDebugging\Unreal.natvis");
        if unreal.is_file() {
            files.push(unreal);
        }
    }
    let mut own = Vec::new();
    for folder in ["Source", "Plugins"] {
        find_natvis(&project.join(folder), &mut own);
    }
    own.sort();
    files.extend(own);
    for path in extra {
        if !files.contains(path) {
            files.push(path.clone());
        }
    }
    files
}

fn find_natvis(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if kind.is_dir() {
            if !name.starts_with('.')
                && !SKIPPED_FOLDERS
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case(&name))
            {
                find_natvis(&path, found);
            }
        } else if kind.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("natvis"))
        {
            found.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn long_values_are_cut() {
        assert_eq!(cut("short"), "short");
        let exact = "a".repeat(MAX_VALUE_CHARS);
        assert_eq!(cut(&exact), exact);
        let long = "é".repeat(MAX_VALUE_CHARS + 5);
        let shown = cut(&long);
        assert_eq!(shown.chars().count(), MAX_VALUE_CHARS + 1);
        assert!(shown.ends_with("é…"));
    }

    #[test]
    fn errors_are_named_for_what_they_are() {
        use Unavailable::*;
        assert_eq!(
            Unavailable::from_message("Value unavailable error for total"),
            OptimizedAway
        );
        assert_eq!(
            Unavailable::from_message("Unable to read memory at Address 0x10"),
            UnreadableMemory
        );
        assert_eq!(
            Unavailable::from_message("Memory access error at ')'"),
            UnreadableMemory
        );
        assert_eq!(Unavailable::from_message("Something else"), Other);
        for u in [OptimizedAway, UnreadableMemory, Other] {
            assert_eq!(Unavailable::from_value(u.text()), Some(u));
        }
        assert_eq!(Unavailable::from_value("42"), None);
    }

    #[test]
    fn pages_are_at_most_a_hundred() {
        assert_eq!(page(&json!({})), (0, PAGE));
        assert_eq!(page(&json!({"start": 100, "count": 100})), (100, 100));
        assert_eq!(page(&json!({"start": 5, "count": 1000})), (5, PAGE));
        assert_eq!(page(&json!({"start": 5, "count": 0})), (5, PAGE));
        assert_eq!(page(&json!({"count": 10})), (0, 10));
    }

    #[test]
    fn reads_a_variables_answer() {
        let (list, more) = variables(&json!({"variables": [
            {"name": "count", "value": "40", "type": "int", "variablesReference": 0},
            {"name": "total", "value": "<optimized away>", "type": "int", "variablesReference": 0},
            {"name": "items", "value": "{ len=250 }", "type": "Vec<u32>", "variablesReference": 3},
        ], "more": true}));
        assert!(more);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].unavailable, None);
        assert_eq!(list[1].unavailable, Some(Unavailable::OptimizedAway));
        assert_eq!(list[2].reference, 3);
        assert_eq!(list[2].type_name, "Vec<u32>");
        let (list, more) = variables(&json!({"variables": []}));
        assert!(list.is_empty() && !more);
    }

    #[test]
    fn finds_the_natvis_files_of_a_project() {
        let dir = tempfile::tempdir().unwrap();
        let engine = dir.path().join("UE_5.5");
        let natvis_dir = engine.join(r"Engine\Extras\VisualStudioDebugging");
        std::fs::create_dir_all(&natvis_dir).unwrap();
        std::fs::write(natvis_dir.join("Unreal.natvis"), "").unwrap();
        let project = dir.path().join("Bastion");
        for file in [
            r"Source\Bastion\Bastion.natvis",
            r"Plugins\Inventory\Source\Inventory.NATVIS",
            r"Plugins\Inventory\Intermediate\Generated.natvis",
            r"Plugins\Inventory\Binaries\Copied.natvis",
            r"Content\Data.natvis",
            r"Source\Bastion\Bastion.cpp",
        ] {
            let path = project.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let extra = vec![
            PathBuf::from(r"C:\Tools\Mine.natvis"),
            project.join(r"Source\Bastion\Bastion.natvis"),
        ];
        let files = natvis_files(&project, Some(&engine), &extra);
        assert_eq!(
            files,
            vec![
                natvis_dir.join("Unreal.natvis"),
                project.join(r"Plugins\Inventory\Source\Inventory.NATVIS"),
                project.join(r"Source\Bastion\Bastion.natvis"),
                PathBuf::from(r"C:\Tools\Mine.natvis"),
            ]
        );
        // No engine natvis there (a source build without Extras), no engine.
        assert_eq!(
            natvis_files(&project, Some(&dir.path().join("none")), &[]).len(),
            2
        );
        assert_eq!(natvis_files(&project, None, &[]).len(), 2);
    }
}

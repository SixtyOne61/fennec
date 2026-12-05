//! "Open in external editor" command lines.

use crate::ExternalEditor;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum EditorPreset {
    VsCode,
    Rider,
    VisualStudio,
    NotepadPlusPlus,
    Sublime,
    Custom,
}

/// Program and arguments to open `file` at `line` (1-based).
pub fn external_editor_command(
    editor: &ExternalEditor,
    file: &Path,
    line: u32,
    column: Option<u32>,
) -> Option<(String, Vec<String>)> {
    let f = file.to_string_lossy().into_owned();
    let line = line.max(1);
    let col = column.unwrap_or(1);
    let (program, args): (&str, Vec<String>) = match editor.preset {
        EditorPreset::VsCode => ("code", vec!["-g".into(), format!("{f}:{line}:{col}")]),
        EditorPreset::Rider => ("rider", vec!["--line".into(), line.to_string(), f]),
        EditorPreset::VisualStudio => ("devenv", vec!["/Edit".into(), f]),
        EditorPreset::NotepadPlusPlus => (
            "notepad++",
            vec![format!("-n{line}"), format!("-c{col}"), f],
        ),
        EditorPreset::Sublime => ("subl", vec![format!("{f}:{line}:{col}")]),
        EditorPreset::Custom => {
            let parts = split_command_line(&editor.command);
            let (program, rest) = parts.split_first()?;
            let args = rest
                .iter()
                .map(|a| {
                    a.replace("{file}", &f)
                        .replace("{line}", &line.to_string())
                        .replace("{column}", &col.to_string())
                })
                .collect();
            return Some((program.clone(), args));
        }
    };
    Some((program.to_string(), args))
}

/// Splits on whitespace, keeping double-quoted parts together.
fn split_command_line(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut has = false;
    for ch in s.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                has = true;
            }
            c if c.is_whitespace() && !quoted => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ed(preset: EditorPreset, command: &str) -> ExternalEditor {
        ExternalEditor {
            preset,
            command: command.into(),
        }
    }

    #[test]
    fn vscode_goto() {
        let (p, a) = external_editor_command(
            &ed(EditorPreset::VsCode, ""),
            Path::new("C:/a b/x.cpp"),
            12,
            Some(4),
        )
        .unwrap();
        assert_eq!(p, "code");
        assert_eq!(a, vec!["-g", "C:/a b/x.cpp:12:4"]);
    }

    #[test]
    fn custom_template_with_quotes() {
        let e = ed(
            EditorPreset::Custom,
            r#""C:\Program Files\Ed\ed.exe" --goto "{file}" {line}"#,
        );
        let (p, a) = external_editor_command(&e, Path::new("C:/a b/x.cpp"), 7, None).unwrap();
        assert_eq!(p, r"C:\Program Files\Ed\ed.exe");
        assert_eq!(a, vec!["--goto", "C:/a b/x.cpp", "7"]);
    }

    #[test]
    fn empty_custom_is_none() {
        assert!(
            external_editor_command(&ed(EditorPreset::Custom, "  "), Path::new("x"), 1, None)
                .is_none()
        );
    }
}

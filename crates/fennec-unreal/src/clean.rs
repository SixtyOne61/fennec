//! Deep clean: delete generated folders of a project (and its plugins).

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CleanTarget {
    /// `Binaries`, `Intermediate`, `DerivedDataCache` or `Saved`.
    pub name: &'static str,
    /// Checked by default in the confirmation dialog.
    pub default_checked: bool,
    /// Every folder deleted for this entry (project + plugins).
    pub paths: Vec<PathBuf>,
    pub bytes: u64,
}

const TARGETS: &[(&str, bool, bool)] = &[
    // name, checked by default, also inside plugins
    ("Binaries", true, true),
    ("Intermediate", true, true),
    ("DerivedDataCache", false, false),
    ("Saved", false, false),
];

fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(_) => e.metadata().map(|m| m.len()).unwrap_or(0),
            Err(_) => 0,
        })
        .sum()
}

fn plugin_dirs(project_root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![project_root.join("Plugins")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let entries: Vec<_> = entries.flatten().collect();
        if entries
            .iter()
            .any(|e| e.path().extension().is_some_and(|x| x == "uplugin"))
        {
            out.push(dir);
        } else {
            stack.extend(
                entries
                    .iter()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                    .map(|e| e.path()),
            );
        }
    }
    out
}

/// Lists what a deep clean would delete, with sizes. Missing folders are skipped.
pub fn plan(project_root: &Path) -> Vec<CleanTarget> {
    let plugins = plugin_dirs(project_root);
    TARGETS
        .iter()
        .filter_map(|&(name, checked, in_plugins)| {
            let mut paths: Vec<PathBuf> = std::iter::once(project_root.join(name))
                .chain(plugins.iter().filter(|_| in_plugins).map(|p| p.join(name)))
                .filter(|p| p.is_dir())
                .collect();
            paths.sort();
            if paths.is_empty() {
                return None;
            }
            let bytes = paths.iter().map(|p| dir_size(p)).sum();
            Some(CleanTarget {
                name,
                default_checked: checked,
                paths,
                bytes,
            })
        })
        .collect()
}

/// Deletes the folders of the selected entries (by name). Re-plans first so
/// only folders inside `project_root` are ever removed.
pub fn execute(project_root: &Path, names: &[String]) -> std::io::Result<u64> {
    let mut freed = 0;
    for t in plan(project_root)
        .into_iter()
        .filter(|t| names.iter().any(|n| n == t.name))
    {
        for p in &t.paths {
            debug_assert!(p.starts_with(project_root));
            std::fs::remove_dir_all(p)?;
        }
        freed += t.bytes;
    }
    Ok(freed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(p: &Path, bytes: usize) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![0u8; bytes]).unwrap();
    }

    #[test]
    fn plans_sizes_including_plugins_then_deletes_selection() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        file(&r.join("Binaries/Win64/a.dll"), 100);
        file(&r.join("Intermediate/x/b.obj"), 50);
        file(&r.join("Saved/Logs/c.log"), 10);
        file(&r.join("Plugins/Tools/MyPlugin/MyPlugin.uplugin"), 1);
        file(&r.join("Plugins/Tools/MyPlugin/Binaries/Win64/p.dll"), 30);
        file(&r.join("Source/Game.cpp"), 5);

        let p = plan(r);
        let names: Vec<_> = p
            .iter()
            .map(|t| (t.name, t.default_checked, t.bytes))
            .collect();
        assert_eq!(
            names,
            vec![
                ("Binaries", true, 130),
                ("Intermediate", true, 50),
                ("Saved", false, 10)
            ]
        );
        assert_eq!(p[0].paths.len(), 2);

        let freed = execute(r, &["Binaries".into(), "Intermediate".into()]).unwrap();
        assert_eq!(freed, 180);
        assert!(!r.join("Binaries").exists());
        assert!(!r.join("Plugins/Tools/MyPlugin/Binaries").exists());
        assert!(r.join("Plugins/Tools/MyPlugin/MyPlugin.uplugin").exists());
        assert!(r.join("Saved/Logs/c.log").exists());
        assert!(r.join("Source/Game.cpp").exists());
    }
}

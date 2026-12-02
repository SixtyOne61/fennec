//! One folder listed on demand for the tree, from directory metadata only.

use crate::Exclusions;
use crate::cloud::is_cloud_only;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderEntry {
    pub name: String,
    pub is_dir: bool,
    /// Excluded itself or through a parent: shown dimmed, never searched.
    pub excluded: bool,
    /// A OneDrive placeholder not stored locally: must not be opened.
    pub cloud_only: bool,
}

/// Lists `dir` (absolute), folders first, then by name ignoring case.
/// `dir_excluded`: whether `dir` itself is excluded (its entries then are).
/// No file is opened: on Windows the type, attributes and sizes come with
/// the directory listing.
pub(crate) fn list_folder(
    exclusions: &Exclusions,
    dir: &Path,
    dir_excluded: bool,
) -> io::Result<Vec<FolderEntry>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(ft) = entry.file_type() else { continue };
        let path = entry.path();
        // A link to a folder (or a junction) is listed as a folder.
        let is_dir = ft.is_dir() || (ft.is_symlink() && path.is_dir());
        let cloud_only = !is_dir && entry.metadata().is_ok_and(|m| is_cloud_only(&m));
        out.push(FolderEntry {
            name: entry.file_name().to_string_lossy().into_owned(),
            is_dir,
            excluded: dir_excluded || exclusions.is_entry_excluded(&path, is_dir),
            cloud_only,
        });
    }
    out.sort_by_cached_key(|e| (!e.is_dir, e.name.to_lowercase(), e.name.clone()));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn folders_first_with_exclusion_flags() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        for d in ["Source", "Saved/Logs", "content"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join(".gitignore"), "*.log\n").unwrap();
        fs::write(root.join("b.txt"), "").unwrap();
        fs::write(root.join("A.uproject"), "").unwrap();
        fs::write(root.join("x.log"), "").unwrap();
        fs::write(root.join("Saved/Logs/Game.txt"), "").unwrap();
        let ex = Exclusions::new(root, &[], &[]);

        let top = list_folder(&ex, root, false).unwrap();
        let summary: Vec<(&str, bool, bool)> = top
            .iter()
            .map(|e| (e.name.as_str(), e.is_dir, e.excluded))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("content", true, false),
                ("Saved", true, true),
                ("Source", true, false),
                (".gitignore", false, false),
                ("A.uproject", false, false),
                ("b.txt", false, false),
                ("x.log", false, true),
            ]
        );
        assert!(top.iter().all(|e| !e.cloud_only));

        // Inside an excluded folder everything is excluded, but still listed.
        let logs = list_folder(&ex, &root.join("Saved"), true).unwrap();
        assert_eq!(logs.len(), 1);
        assert!(logs[0].excluded && logs[0].is_dir);
    }

    #[test]
    fn missing_folder_is_an_error() {
        let t = tempfile::tempdir().unwrap();
        let ex = Exclusions::new(t.path(), &[], &[]);
        assert!(list_folder(&ex, &t.path().join("nope"), false).is_err());
    }
}

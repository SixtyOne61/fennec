//! The `ai` folder: `%LOCALAPPDATA%\Fennec\ai\` with `bin\`, `models\` and
//! `vectors\`. Shared by every project, outside OneDrive.

use crate::assets::{Asset, AssetKind};
use std::fs;
use std::path::{Path, PathBuf};

/// Written last inside an extracted folder: a folder without it is an
/// interrupted extraction.
pub const COMPLETE_MARKER: &str = ".complete";
/// Suffix of a file still downloading.
pub const PART_SUFFIX: &str = ".part";
/// Suffix of a folder still extracting.
pub const EXTRACTING_SUFFIX: &str = ".extracting";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiDir {
    root: PathBuf,
}

impl AiDir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// `%LOCALAPPDATA%\Fennec\ai`; `None` when the system has no such folder.
    pub fn system() -> Option<Self> {
        let base = directories::BaseDirs::new()?;
        Some(Self::new(base.data_local_dir().join("Fennec").join("ai")))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn bin(&self) -> PathBuf {
        self.root.join("bin")
    }

    pub fn models(&self) -> PathBuf {
        self.root.join("models")
    }

    pub fn vectors(&self) -> PathBuf {
        self.root.join("vectors")
    }

    /// Where the download of `asset` is written (the zip, or the model).
    pub fn download_path(&self, asset: &Asset) -> PathBuf {
        match asset.kind {
            AssetKind::Zip { .. } => self.bin().join(asset.file_name),
            AssetKind::Model => self.models().join(asset.file_name),
        }
    }

    /// Where `asset` is once installed: the extracted folder, or the model.
    pub fn installed_path(&self, asset: &Asset) -> PathBuf {
        match asset.kind {
            AssetKind::Zip { dir } => self.bin().join(dir),
            AssetKind::Model => self.models().join(asset.file_name),
        }
    }

    /// Installed and complete. A model's hash was checked before it got its
    /// final name; its size is checked again here (cheap).
    pub fn is_installed(&self, asset: &Asset) -> bool {
        let path = self.installed_path(asset);
        match asset.kind {
            AssetKind::Zip { .. } => path.join(COMPLETE_MARKER).is_file(),
            AssetKind::Model => fs::metadata(&path).is_ok_and(|m| m.len() == asset.size),
        }
    }

    /// `llama-server.exe` of the pinned build, if installed.
    pub fn server_exe(&self, server: &Asset) -> Option<PathBuf> {
        self.is_installed(server)
            .then(|| self.installed_path(server).join("llama-server.exe"))
    }
}

/// Bytes used by a file or a folder (0 when absent).
pub fn disk_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    fs::read_dir(path)
        .map(|entries| entries.flatten().map(|e| disk_size(&e.path())).sum())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{EMBEDDING_MODEL, LLAMA_SERVER};

    #[test]
    fn paths_follow_the_layout() {
        let d = AiDir::new(r"C:\ai");
        assert_eq!(
            d.installed_path(&LLAMA_SERVER),
            Path::new(r"C:\ai\bin\b12774")
        );
        assert_eq!(
            d.download_path(&LLAMA_SERVER),
            Path::new(r"C:\ai\bin\llama-b12774-bin-win-vulkan-x64.zip")
        );
        assert_eq!(
            d.installed_path(&EMBEDDING_MODEL),
            d.download_path(&EMBEDDING_MODEL)
        );
        assert!(AiDir::system().unwrap().root().ends_with("Fennec/ai"));
    }

    #[test]
    fn installed_means_complete() {
        let tmp = tempfile::tempdir().unwrap();
        let d = AiDir::new(tmp.path());
        let bin = d.installed_path(&LLAMA_SERVER);
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("llama-server.exe"), b"x").unwrap();
        assert!(!d.is_installed(&LLAMA_SERVER), "no marker: interrupted");
        fs::write(bin.join(COMPLETE_MARKER), b"").unwrap();
        assert!(d.is_installed(&LLAMA_SERVER));
        assert!(
            d.server_exe(&LLAMA_SERVER)
                .unwrap()
                .ends_with("llama-server.exe")
        );

        fs::create_dir_all(d.models()).unwrap();
        fs::write(d.installed_path(&EMBEDDING_MODEL), b"short").unwrap();
        assert!(!d.is_installed(&EMBEDDING_MODEL), "wrong size");
        assert_eq!(disk_size(tmp.path()), 1 + 5);
    }
}

//! OneDrive "files on demand" placeholders.
//!
//! Reading a placeholder that is not stored locally makes OneDrive download
//! it, so such files are never opened: listing uses directory metadata only
//! and readers check [`is_cloud_only`] first.

use std::fs::Metadata;

const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

/// Whether Windows file attributes mark content that is not on disk.
pub fn is_cloud_only_attributes(attributes: u32) -> bool {
    attributes
        & (FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
        != 0
}

/// Whether opening the file would download it. Use metadata obtained
/// without opening the file (`DirEntry::metadata`, `fs::symlink_metadata`).
#[cfg(windows)]
pub fn is_cloud_only(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    is_cloud_only_attributes(meta.file_attributes())
}

#[cfg(not(windows))]
pub fn is_cloud_only(_meta: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recall_and_offline_attributes_are_cloud_only() {
        // Values seen on OneDrive files: pinned/local, then online-only.
        const ARCHIVE: u32 = 0x20;
        const PINNED: u32 = 0x0008_0000;
        const UNPINNED: u32 = 0x0010_0000;
        assert!(!is_cloud_only_attributes(ARCHIVE));
        assert!(!is_cloud_only_attributes(ARCHIVE | PINNED));
        assert!(is_cloud_only_attributes(
            ARCHIVE | UNPINNED | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
        ));
        assert!(is_cloud_only_attributes(FILE_ATTRIBUTE_OFFLINE));
        assert!(is_cloud_only_attributes(FILE_ATTRIBUTE_RECALL_ON_OPEN));
    }

    #[test]
    fn a_local_file_is_not_cloud_only() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("a.txt");
        std::fs::write(&p, "x").unwrap();
        assert!(!is_cloud_only(&std::fs::symlink_metadata(&p).unwrap()));
    }
}

//! Project files for the core navigation features: exclusions, on-demand
//! folder listing (tree), one lazily started watcher per project, and the
//! compact list of files fuzzy search runs over, the Ctrl+P matcher
//! ([`FuzzyPicker`]) and text search. No Tauri here.
//!
//! [`ProjectFiles`] is the per-project handle. Nothing is read until it is
//! used: the tree lists folders one at a time, the fuzzy list is walked on
//! first use, the watcher starts with the first subscriber or fuzzy list.

pub mod cloud;
mod debounce;
mod exclusions;
mod file_list;
mod fuzzy;
mod listing;
mod project;
mod search;
mod watcher;

pub use debounce::{Change, ChangeKind, WatchEvent};
pub use exclusions::{DEFAULT_EXCLUDED_DIRS, DEFAULT_FUZZY_EXCLUDES, Exclusions, IGNORE_FILES};
pub use file_list::{FileList, FileUse};
pub use fuzzy::{FuzzyMatch, FuzzyPicker, MAX_RECENT_FILES, MAX_RESULTS, touch_recent};
pub use listing::FolderEntry;
pub use project::{ProjectFiles, SubscriptionId};
pub use search::{
    CancelToken, ExtraTree, FileMatches, LineMatch, MAX_FILE_SIZE, MAX_MATCHES, SearchError,
    SearchQuery, SearchSummary, TextSearch,
};

/// Errors from [`ProjectFiles`].
#[derive(Debug, thiserror::Error)]
pub enum FilesError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// The relative path is absolute or goes up (`..`).
    #[error("path outside the project: {}", .0.display())]
    OutsideProject(std::path::PathBuf),
    #[error("cannot watch the project: {0}")]
    Watch(#[from] notify::Error),
}

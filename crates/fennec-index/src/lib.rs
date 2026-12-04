//! The symbol index behind the `index` module: Unreal macro masking
//! ([ADR-0007](../../docs/adr/0007-mask-unreal-macros.md)), tree-sitter C++
//! parsing ([ADR-0005](../../docs/adr/0005-tree-sitter-not-clangd.md)), a
//! SQLite cache ([ADR-0006](../../docs/adr/0006-sqlite-index-cache.md)) and
//! the lookups the UI needs. No Tauri here.

mod counterpart;
mod csharp;
mod engine;
mod indexer;
mod locals;
mod mask;
mod module;
mod query;
mod resolve;
mod store;
mod symbol_picker;
mod symbols;

pub use counterpart::{counterpart_names, counterparts_among};
pub use csharp::parse_csharp;
pub use engine::{engine_database, engine_search_tree, forget_other_builds};
pub use indexer::{
    CPP_EXTENSIONS, CSHARP_EXTENSIONS, Index, IndexError, IndexOptions, IndexState, IndexStatus,
    UNREAL_CODE_ROOTS, is_cpp_file, is_csharp_file, is_indexed_file, unreal_code_roots,
};
pub use locals::{LocalDeclaration, local_declaration};
pub use mask::mask;
pub use module::{
    IndexModule, MODULE_ID, engine_headers_wanted, options_from, parse_macros, settings,
};
pub use query::{IncludeRef, SymbolHit};
pub use resolve::{DefinitionQuery, Definitions, module_of, normalize_include};
pub use symbol_picker::{MAX_SYMBOL_RESULTS, OutlineEntry, SymbolMatch, SymbolPicker, outline_of};
pub use symbols::{FileSymbols, Include, Symbol, SymbolKind, parse_cpp};

use std::path::{Path, PathBuf};

/// Where the index of the project at `root` lives:
/// `%LOCALAPPDATA%\Fennec\index\<hash of the path>.db` (ADR-0006). It is a
/// cache, so it goes in the local, non-roaming folder. `None` when the
/// system has no such folder.
pub fn project_database(root: &Path) -> Option<PathBuf> {
    let dir = directories::BaseDirs::new()?
        .data_local_dir()
        .join("Fennec")
        .join("index");
    Some(dir.join(format!("{}.db", path_hash(root))))
}

/// Stable hash of a path, ignoring case and separator style (Windows paths
/// are case-insensitive): 16 hex digits of FNV-1a.
pub fn path_hash(path: &Path) -> String {
    let normalized = path.to_string_lossy().replace('\\', "/").to_lowercase();
    let normalized = normalized.trim_end_matches('/');
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in normalized.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_ignores_case_and_separators() {
        let a = path_hash(Path::new(r"C:\Users\Me\Game"));
        assert_eq!(a, path_hash(Path::new("c:/users/me/game/")));
        assert_ne!(a, path_hash(Path::new(r"C:\Users\Me\Other")));
        assert_eq!(a.len(), 16);
    }

    #[test]
    fn the_database_is_in_the_local_index_folder() {
        let p = project_database(Path::new(r"C:\Game")).expect("local dir");
        assert!(p.ends_with(format!(
            "Fennec/index/{}.db",
            path_hash(Path::new(r"C:\Game"))
        )));
    }
}

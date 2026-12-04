//! Header / source toggle (Alt+O) and "who includes this file".

use crate::indexer::{Index, lock};
use crate::query::IncludeRef;
use crate::resolve::module_of;
use std::collections::HashMap;

const HEADERS: &[&str] = &["h", "hpp", "hh", "hxx"];
const SOURCES: &[&str] = &["cpp", "cc", "cxx", "c"];
/// Included code that is neither: offered last from a header or source.
const INLINE: &[&str] = &["inl", "ipp"];

fn split(path: &str) -> Option<(&str, &str, &str)> {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let (stem, ext) = name.rsplit_once('.')?;
    Some((dir, stem, ext))
}

/// Extensions of the files that may go with `ext`, most likely first.
fn counterpart_exts(ext: &str) -> Vec<&'static str> {
    let ext = ext.to_ascii_lowercase();
    let is = |list: &[&str]| list.contains(&ext.as_str());
    if is(HEADERS) {
        SOURCES.iter().chain(INLINE).copied().collect()
    } else if is(SOURCES) {
        HEADERS.iter().chain(INLINE).copied().collect()
    } else if is(INLINE) {
        HEADERS.iter().chain(SOURCES).copied().collect()
    } else {
        Vec::new()
    }
}

/// Lowercase file names that may be the counterpart of `path`: `foo.h` goes
/// with `foo.cpp`, `foo.cc`..., `foo.cpp` with `foo.h`, `foo.hpp`...
/// Empty for a file that is not C++.
pub fn counterpart_names(path: &str) -> Vec<String> {
    let Some((_, stem, ext)) = split(path) else {
        return Vec::new();
    };
    let stem = stem.to_lowercase();
    counterpart_exts(ext)
        .into_iter()
        .map(|e| format!("{stem}.{e}"))
        .collect()
}

/// Folders (last segment swapped) that mirror `dir` in Unreal's layout:
/// `Public` and `Classes` headers against `Private` sources.
fn mirrored_dirs(dir: &str) -> Vec<String> {
    let segs: Vec<&str> = dir.split('/').collect();
    let Some(i) = segs.iter().rposition(|s| {
        ["public", "private", "classes", "internal"].contains(&s.to_ascii_lowercase().as_str())
    }) else {
        return Vec::new();
    };
    let swaps: &[&str] = match segs[i].to_ascii_lowercase().as_str() {
        "public" => &["Private", "Internal"],
        "classes" => &["Private"],
        "private" => &["Public", "Classes", "Internal"],
        _ => &["Private", "Public"],
    };
    swaps
        .iter()
        .map(|swap| {
            let mut s = segs.clone();
            s[i] = swap;
            s.join("/")
        })
        .collect()
}

/// Orders `candidates` (files that have a counterpart's name) for `from`:
/// same folder, the mirrored folder, same module, preferred extension,
/// shortest path.
fn rank(from: &str, mut candidates: Vec<String>) -> Vec<String> {
    let (dir, _, ext) = split(from).unwrap_or(("", "", ""));
    let exts = counterpart_exts(ext);
    let mirrors: Vec<String> = mirrored_dirs(dir)
        .into_iter()
        .map(|d| d.to_lowercase())
        .collect();
    let module = module_of(from);
    candidates.sort_by_cached_key(|c| {
        let (cdir, _, cext) = split(c).unwrap_or(("", "", ""));
        let pref = exts
            .iter()
            .position(|e| e.eq_ignore_ascii_case(cext))
            .unwrap_or(usize::MAX);
        (
            !cdir.eq_ignore_ascii_case(dir),
            !mirrors.contains(&cdir.to_lowercase()),
            !(module.is_some() && module_of(c) == module),
            pref,
            c.len(),
            c.clone(),
        )
    });
    candidates
}

/// The counterparts of `from` among `files` (relative paths), best first:
/// the fallback when there is no index.
pub fn counterparts_among<'a>(from: &str, files: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let names = counterpart_names(from);
    if names.is_empty() {
        return Vec::new();
    }
    let found = files
        .into_iter()
        .filter(|p| {
            let name = p.rsplit('/').next().unwrap_or(p).to_lowercase();
            *p != from && names.contains(&name)
        })
        .map(String::from)
        .collect();
    rank(from, found)
}

impl Index {
    /// The source file of a header, or the header of a source file, best
    /// first. Several when the project has more than one file of that name.
    pub fn counterparts(&self, from: &str) -> Vec<String> {
        let names = counterpart_names(from);
        if names.is_empty() {
            return Vec::new();
        }
        let conn = lock(&self.inner.reader);
        let marks = vec!["?"; names.len()].join(",");
        let sql = format!("SELECT path FROM files WHERE basename IN ({marks})");
        let run = || -> rusqlite::Result<Vec<String>> {
            let mut stmt = conn.prepare_cached(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(&names), |r| r.get(0))?;
            rows.collect()
        };
        let found = run()
            .unwrap_or_default()
            .into_iter()
            .filter(|p| p != from)
            .collect();
        rank(from, found)
    }

    /// The `#include` lines that mean the file `target` (relative path):
    /// lines naming a file called like it, kept when they resolve to it.
    pub fn who_includes(&self, target: &str) -> Vec<IncludeRef> {
        let Some(basename) = target.rsplit('/').next().map(str::to_lowercase) else {
            return Vec::new();
        };
        let rows: Vec<IncludeRef> = {
            let conn = lock(&self.inner.reader);
            let run = || -> rusqlite::Result<Vec<IncludeRef>> {
                let mut stmt = conn.prepare_cached(
                    "SELECT f.path, i.line, i.path FROM includes i JOIN files f ON f.id = i.file_id
                     WHERE i.basename = ?1 ORDER BY f.path, i.line",
                )?;
                let rows = stmt.query_map([&basename], |r| {
                    Ok(IncludeRef {
                        file: r.get(0)?,
                        line: r.get(1)?,
                        include: r.get(2)?,
                    })
                })?;
                rows.collect()
            };
            run().unwrap_or_default()
        };
        let mut resolved: HashMap<(String, String), Option<String>> = HashMap::new();
        rows.into_iter()
            .filter(|r| {
                resolved
                    .entry((r.file.clone(), r.include.clone()))
                    .or_insert_with(|| self.resolve_include(&r.file, &r.include))
                    .as_deref()
                    == Some(target)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn among(from: &str, files: &[&str]) -> Vec<String> {
        counterparts_among(from, files.iter().copied())
    }

    #[test]
    fn names_follow_the_extension() {
        assert_eq!(
            counterpart_names("Source/G/Public/Hero.h"),
            [
                "hero.cpp", "hero.cc", "hero.cxx", "hero.c", "hero.inl", "hero.ipp"
            ]
        );
        assert_eq!(counterpart_names("a/Hero.CPP")[0], "hero.h");
        assert!(counterpart_names("a/Hero.inl").contains(&"hero.h".to_string()));
        assert!(counterpart_names("a/Hero.cs").is_empty());
        assert!(counterpart_names("a/Makefile").is_empty());
    }

    #[test]
    fn public_headers_go_with_private_sources() {
        let files = [
            "Source/Game/Public/Hero.h",
            "Source/Game/Private/Hero.cpp",
            "Source/Other/Private/Hero.cpp",
        ];
        assert_eq!(
            among("Source/Game/Public/Hero.h", &files),
            [
                "Source/Game/Private/Hero.cpp",
                "Source/Other/Private/Hero.cpp"
            ]
        );
        assert_eq!(
            among("Source/Game/Private/Hero.cpp", &files),
            ["Source/Game/Public/Hero.h"]
        );
    }

    #[test]
    fn classes_headers_go_with_private_sources() {
        let files = ["Source/G/Classes/Hero.h", "Source/G/Private/Hero.cpp"];
        assert_eq!(
            among("Source/G/Classes/Hero.h", &files),
            ["Source/G/Private/Hero.cpp"]
        );
        assert_eq!(
            among("Source/G/Private/Hero.cpp", &files),
            ["Source/G/Classes/Hero.h"]
        );
    }

    #[test]
    fn subfolders_are_mirrored() {
        let files = [
            "Source/G/Public/Combat/Hit.h",
            "Source/G/Public/Other/Hit.h",
            "Source/G/Private/Combat/Hit.cpp",
        ];
        assert_eq!(
            among("Source/G/Private/Combat/Hit.cpp", &files),
            [
                "Source/G/Public/Combat/Hit.h",
                "Source/G/Public/Other/Hit.h"
            ]
        );
    }

    #[test]
    fn the_same_folder_comes_first() {
        let files = ["Src/Hero.h", "Src/Hero.cpp", "Src/Old/Hero.cpp"];
        assert_eq!(
            among("Src/Hero.h", &files),
            ["Src/Hero.cpp", "Src/Old/Hero.cpp"]
        );
    }

    #[test]
    fn a_header_prefers_a_source_over_an_inline_file() {
        let files = ["a/Hero.h", "a/Hero.inl", "a/Hero.cpp"];
        assert_eq!(among("a/Hero.h", &files), ["a/Hero.cpp", "a/Hero.inl"]);
        // From the inline file: the header first.
        assert_eq!(among("a/Hero.inl", &files), ["a/Hero.h", "a/Hero.cpp"]);
    }

    #[test]
    fn case_is_ignored_and_other_files_are_not_matches() {
        let files = ["a/hero.CPP", "a/Hero.txt", "a/Hero2.cpp", "a/Hero.h"];
        assert_eq!(among("a/Hero.h", &files), ["a/hero.CPP"]);
    }

    #[test]
    fn nothing_to_toggle_to() {
        assert!(among("a/Hero.h", &["a/Hero.h", "a/Other.cpp"]).is_empty());
        assert!(among("a/readme.md", &["a/readme.cpp"]).is_empty());
    }

    #[test]
    fn mirrored_folders_swap_the_layout_segment() {
        assert_eq!(
            mirrored_dirs("Source/G/Public/Sub"),
            ["Source/G/Private/Sub", "Source/G/Internal/Sub"]
        );
        assert_eq!(
            mirrored_dirs("Source/G/Private"),
            ["Source/G/Public", "Source/G/Classes", "Source/G/Internal"]
        );
        assert!(mirrored_dirs("Src/Game").is_empty());
    }
}

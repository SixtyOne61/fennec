//! Ctrl+P matching: a [`FuzzyPicker`] holds the `nucleo` items of one
//! picker session (built when the picker opens, dropped when it closes) and
//! answers each query with the best matches, recently opened files first.

use crate::FileList;
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// Results shown by the picker (spec: max 50).
pub const MAX_RESULTS: usize = 50;

/// Recently opened files remembered per project.
pub const MAX_RECENT_FILES: usize = 50;

/// One path the picker can match. ASCII paths (the usual case) are matched
/// on their bytes; others also keep their characters, as `nucleo` wants.
struct Item {
    path: Box<str>,
    chars: Option<Box<[char]>>,
}

impl Item {
    fn new(path: &str) -> Self {
        let chars = (!path.is_ascii()).then(|| nucleo_matcher::chars::graphemes(path).collect());
        Self {
            path: path.into(),
            chars,
        }
    }

    fn haystack(&self) -> Utf32Str<'_> {
        match &self.chars {
            Some(c) => Utf32Str::Unicode(c),
            None => Utf32Str::Ascii(self.path.as_bytes()),
        }
    }
}

/// A file found by a query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuzzyMatch {
    /// Relative path, `/`-separated.
    pub path: String,
    /// Matched character positions in `path` (sorted, for highlighting).
    pub indices: Vec<u32>,
    /// The file is in the recently opened list.
    pub recent: bool,
}

/// Matching state of one open picker: a snapshot of the fuzzy file list
/// and the matcher's buffers. Drop it when the picker closes.
pub struct FuzzyPicker {
    items: Vec<Item>,
    /// Item index -> position in the recent list (0 = most recent).
    recent: HashMap<u32, u32>,
    /// Item indices of the recent files, most recent first.
    recent_order: Vec<u32>,
    matcher: Matcher,
}

impl std::fmt::Debug for FuzzyPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FuzzyPicker")
            .field("items", &self.items.len())
            .field("recent", &self.recent_order.len())
            .finish()
    }
}

/// A scored candidate, before the top results are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Scored {
    pub index: u32,
    pub score: u32,
    /// Position in the recent list, if recently opened.
    pub recent: Option<u32>,
    /// Path length in characters: shorter paths win ties.
    pub len: u32,
}

/// Ranking: recently opened files first, then by score, then the more
/// recent, then the shorter path, then list order (folders first, by name).
pub(crate) fn compare(a: &Scored, b: &Scored) -> Ordering {
    b.recent
        .is_some()
        .cmp(&a.recent.is_some())
        .then(b.score.cmp(&a.score))
        .then(a.recent.cmp(&b.recent))
        .then(a.len.cmp(&b.len))
        .then(a.index.cmp(&b.index))
}

/// Keeps the best `limit` candidates, in ranking order.
pub(crate) fn top(mut scored: Vec<Scored>, limit: usize) -> Vec<Scored> {
    if scored.len() > limit && limit > 0 {
        scored.select_nth_unstable_by(limit - 1, compare);
    }
    scored.truncate(limit);
    scored.sort_unstable_by(compare);
    scored
}

impl FuzzyPicker {
    /// Snapshot of `list`. `recent` holds relative paths, most recent
    /// first; matched against the list ignoring case, missing ones skipped.
    pub fn new(list: &FileList, recent: &[String]) -> Self {
        let mut b = Builder::new(recent, list.len());
        list.for_each(|p| b.push(p));
        b.finish()
    }

    /// Same as [`Self::new`] from any list of relative paths.
    pub fn from_paths<'a>(paths: impl IntoIterator<Item = &'a str>, recent: &[String]) -> Self {
        let mut b = Builder::new(recent, 0);
        for p in paths {
            b.push(p);
        }
        b.finish()
    }

    /// Number of files the picker searches.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Best matches for `query` on the relative path, at most `limit`.
    /// An empty query lists the recent files. The query uses fzf syntax
    /// (space-separated words, `^prefix`, `suffix$`, `'exact`, `!not`);
    /// smart case.
    pub fn search(&mut self, query: &str, limit: usize) -> Vec<FuzzyMatch> {
        let query = query.trim();
        if query.is_empty() {
            return self
                .recent_order
                .iter()
                .take(limit)
                .map(|&i| FuzzyMatch {
                    path: self.items[i as usize].path.to_string(),
                    indices: Vec::new(),
                    recent: true,
                })
                .collect();
        }
        let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
        let mut scored = Vec::new();
        for (i, item) in self.items.iter().enumerate() {
            let haystack = item.haystack();
            if let Some(score) = pattern.score(haystack, &mut self.matcher) {
                let index = i as u32;
                scored.push(Scored {
                    index,
                    score,
                    recent: self.recent.get(&index).copied(),
                    len: haystack.len() as u32,
                });
            }
        }
        let mut indices = Vec::new();
        top(scored, limit)
            .into_iter()
            .map(|s| {
                let item = &self.items[s.index as usize];
                indices.clear();
                pattern.indices(item.haystack(), &mut self.matcher, &mut indices);
                indices.sort_unstable();
                indices.dedup();
                FuzzyMatch {
                    path: item.path.to_string(),
                    indices: indices.clone(),
                    recent: s.recent.is_some(),
                }
            })
            .collect()
    }
}

struct Builder {
    items: Vec<Item>,
    /// Lowercased recent path -> its position in the recent list.
    wanted: HashMap<String, u32>,
    /// Lengths of the wanted paths: other paths are not lowercased.
    lengths: HashSet<usize>,
    found: Vec<Option<u32>>,
}

impl Builder {
    fn new(recent: &[String], capacity: usize) -> Self {
        let mut wanted = HashMap::new();
        for (i, r) in recent.iter().enumerate() {
            wanted
                .entry(r.replace('\\', "/").to_lowercase())
                .or_insert(i as u32);
        }
        Self {
            items: Vec::with_capacity(capacity),
            lengths: wanted.keys().map(String::len).collect(),
            found: vec![None; recent.len()],
            wanted,
        }
    }

    fn push(&mut self, path: &str) {
        let index = self.items.len() as u32;
        if self.lengths.contains(&path.len())
            && let Some(&r) = self.wanted.get(&path.to_lowercase())
        {
            self.found[r as usize].get_or_insert(index);
        }
        self.items.push(Item::new(path));
    }

    fn finish(self) -> FuzzyPicker {
        let recent_order: Vec<u32> = self.found.into_iter().flatten().collect();
        let recent = recent_order
            .iter()
            .enumerate()
            .map(|(rank, &i)| (i, rank as u32))
            .collect();
        FuzzyPicker {
            items: self.items,
            recent,
            recent_order,
            matcher: Matcher::new(Config::DEFAULT.match_paths()),
        }
    }
}

/// Moves `rel` to the front of a recently opened list (`/`-separated,
/// compared ignoring case), keeping at most `max` entries. Returns `false`
/// when the list did not change (already first).
pub fn touch_recent(list: &mut Vec<String>, rel: &str, max: usize) -> bool {
    let rel = rel.replace('\\', "/");
    if list.first().is_some_and(|f| *f == rel) {
        return false;
    }
    list.retain(|p| !p.eq_ignore_ascii_case(&rel));
    list.insert(0, rel);
    list.truncate(max);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker(paths: &[&str], recent: &[&str]) -> FuzzyPicker {
        let recent: Vec<String> = recent.iter().map(|s| s.to_string()).collect();
        FuzzyPicker::from_paths(paths.iter().copied(), &recent)
    }

    fn paths(m: &[FuzzyMatch]) -> Vec<&str> {
        m.iter().map(|m| m.path.as_str()).collect()
    }

    #[test]
    fn empty_query_lists_recent_files_that_still_exist() {
        let mut p = picker(
            &["Source/A.h", "Source/B.cpp", "README.md"],
            &["readme.md", "Gone.h", "Source/B.cpp"],
        );
        let m = p.search("  ", 50);
        assert_eq!(paths(&m), ["README.md", "Source/B.cpp"]);
        assert!(m.iter().all(|m| m.recent && m.indices.is_empty()));
        assert_eq!(paths(&p.search("", 1)), ["README.md"]);
    }

    #[test]
    fn recent_files_come_first_even_with_a_weaker_score() {
        let mut p = picker(
            &["Source/Game/Player.h", "Source/Game/Pickup/Layer.h"],
            &["Source/Game/Pickup/Layer.h"],
        );
        let m = p.search("player", 50);
        assert_eq!(
            paths(&m),
            ["Source/Game/Pickup/Layer.h", "Source/Game/Player.h"]
        );
        assert!(m[0].recent && !m[1].recent);
        // Without recent files, the better match wins.
        let mut p = picker(&["Source/Game/Pickup/Layer.h", "Source/Game/Player.h"], &[]);
        assert_eq!(paths(&p.search("player", 50))[0], "Source/Game/Player.h");
    }

    #[test]
    fn ranking_order() {
        let s = |index, score, recent, len| Scored {
            index,
            score,
            recent,
            len,
        };
        let ranked = top(
            vec![
                s(0, 50, None, 10),
                s(1, 10, Some(1), 10),
                s(2, 10, Some(0), 10),
                s(3, 90, None, 10),
                s(4, 50, None, 5),
                s(5, 20, Some(4), 10),
            ],
            5,
        );
        let order: Vec<u32> = ranked.iter().map(|s| s.index).collect();
        // Recent by score, then by recency; others by score, then length.
        assert_eq!(order, [5, 2, 1, 3, 4]);
    }

    #[test]
    fn match_indices_point_at_the_matched_characters() {
        let mut p = picker(&["Source/Foo.h"], &[]);
        let m = p.search("foo", 50);
        assert_eq!(m[0].indices, [7, 8, 9]);
        let m = p.search("src foo", 50);
        assert_eq!(m.len(), 1);
        assert!(m[0].indices.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn queries_match_the_relative_path_and_respect_the_limit() {
        let list: Vec<String> = (0..200)
            .map(|i| format!("Mod{i}/Private/F{i}.cpp"))
            .collect();
        let mut p = FuzzyPicker::from_paths(list.iter().map(String::as_str), &[]);
        assert_eq!(p.len(), 200);
        assert_eq!(p.search("cpp", MAX_RESULTS).len(), MAX_RESULTS);
        assert_eq!(
            paths(&p.search("mod12/f12", 50))[0],
            "Mod12/Private/F12.cpp"
        );
        assert!(p.search("zzz", 50).is_empty());
    }

    #[test]
    fn non_ascii_paths_are_returned_intact() {
        let mut p = picker(
            &["Docs/Réglages.md", "Docs/Other.md"],
            &["docs/réglages.md"],
        );
        let m = p.search("regl", 50);
        assert_eq!(m[0].path, "Docs/Réglages.md");
        assert!(m[0].recent);
    }

    #[test]
    fn built_from_the_file_list() {
        let mut list = FileList::new();
        list.insert("Source/A.h");
        list.insert("Config/DefaultGame.ini");
        let mut p = FuzzyPicker::new(&list, &["Source/A.h".into()]);
        assert_eq!(p.len(), 2);
        assert_eq!(paths(&p.search("", 50)), ["Source/A.h"]);
        assert_eq!(paths(&p.search("dg", 50)), ["Config/DefaultGame.ini"]);
    }

    #[test]
    fn touch_recent_moves_to_front_and_bounds_the_list() {
        let mut l = vec!["a.h".to_string(), "b.h".into(), "c.h".into()];
        assert!(!touch_recent(&mut l, "a.h", 3));
        assert!(touch_recent(&mut l, "C.H", 3));
        assert_eq!(l, ["C.H", "a.h", "b.h"]);
        assert!(touch_recent(&mut l, r"Source\d.h", 3));
        assert_eq!(l, ["Source/d.h", "C.H", "a.h"]);
    }

    /// 30,000 paths, a few keystrokes: must stay well under a frame.
    /// Timing is only asserted in release builds (`cargo test --release`).
    #[test]
    fn typing_on_30k_files_is_fast() {
        let list: Vec<String> = (0..30_000)
            .map(|i| {
                format!(
                    "Source/Module{}/{}/Sub{}/File{i}.{}",
                    i % 100,
                    if i % 2 == 0 { "Public" } else { "Private" },
                    i % 10,
                    if i % 2 == 0 { "h" } else { "cpp" }
                )
            })
            .collect();
        let start = std::time::Instant::now();
        let mut p = FuzzyPicker::from_paths(list.iter().map(String::as_str), &[]);
        let build = start.elapsed();
        let mut worst = std::time::Duration::ZERO;
        for q in [
            "f",
            "fi",
            "fil",
            "file",
            "file12",
            "mod4 pub file12",
            "sub3/file",
        ] {
            let t = std::time::Instant::now();
            let m = p.search(q, MAX_RESULTS);
            worst = worst.max(t.elapsed());
            assert!(!m.is_empty());
        }
        eprintln!("30k paths: build {build:?}, worst query {worst:?}");
        if !cfg!(debug_assertions) {
            assert!(worst.as_millis() < 30, "worst query {worst:?}");
        }
    }
}

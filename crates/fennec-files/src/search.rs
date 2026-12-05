//! Project-wide text search (the Search view).
//!
//! The project's files come from its in-memory file list
//! ([`ProjectFiles::searchable_files`], walked once and kept up to date by
//! the watcher), a batch at a time, so a search does not walk the disk.
//! Several threads read them: files are read whole (they are capped at
//! [`MAX_FILE_SIZE`]) and searched with one `regex::bytes` pass over the
//! buffer, so the regex literal prefilter skips most of the text; line
//! numbers are counted between matches only. Extra trees (the engine's
//! headers) are walked on disk with the parallel `ignore` walker.
//!
//! Skipped: binary files, by extension without reading them (an Unreal
//! project holds ~250,000 `.uasset`, which are not even in the list) or by
//! content (a NUL byte, after decoding UTF-16 with a BOM), files over
//! [`MAX_FILE_SIZE`], OneDrive placeholders not on disk.

use crate::ProjectFiles;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::{DirEntry, WalkBuilder, WalkState};
use regex::bytes::{Regex, RegexBuilder};
use serde::Serialize;
use std::fs::{File, Metadata};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

/// Paths taken from the project's file list at a time.
const FEED_BATCH: usize = 256;

/// Matches reported by one search at most; [`SearchSummary::limit_reached`]
/// tells when there were more.
pub const MAX_MATCHES: usize = 10_000;

/// Larger files are skipped (generated code, data dumps).
pub const MAX_FILE_SIZE: u64 = 2 * 1024 * 1024;

/// Extensions of files never read: the list of `isBinaryName` in
/// `app/src/lib/fileTree.ts` (the tree does not open them either).
const BINARY_EXTENSIONS: &str = "    uasset umap uexp ubulk upk pak ucas utoc ushaderbytecode     png jpg jpeg gif bmp tga psd ico cur webp avif heic exr hdr dds ktx tif tiff xcf     wav mp3 ogg flac aac m4a wma mp4 mov avi webm mkv bik bk2     fbx blend max mb 3ds glb abc     exe dll pdb lib obj o a so dylib exp ilk idb pch ipch ifc res     zip 7z rar gz tgz tar bz2 xz nupkg jar class wasm     ttf otf ttc woff woff2 pdf doc docx xls xlsx ppt pptx     db sqlite bin dat cache";

pub(crate) fn is_binary_name(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        BINARY_EXTENSIONS
            .split_ascii_whitespace()
            .any(|b| b.eq_ignore_ascii_case(e))
    })
}

/// Bytes of a line sent for display, at most.
const PREVIEW_BYTES: usize = 300;
/// Bytes kept before the first match when a long line is cut.
const PREVIEW_CONTEXT: usize = 40;

/// What to look for. Globs use `.gitignore` syntax relative to the project
/// root (`*.h`, `Source/`, `Plugins/**/Private/`); an entry may hold several
/// separated by commas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchQuery {
    pub pattern: String,
    /// `pattern` is a regular expression (else a literal).
    pub regex: bool,
    pub match_case: bool,
    /// Only matches not preceded or followed by a word character.
    pub whole_word: bool,
    /// When not empty, only files matching one of these are searched.
    pub include: Vec<String>,
    /// Files and folders left out, on top of the project exclusions.
    pub exclude: Vec<String>,
}

/// A folder tree outside the project searched along with it (the engine's
/// public headers). Its files are reported with their absolute path,
/// `/`-separated; the project's exclusions do not apply to it, while the
/// include / exclude globs of the query are tried on the path relative to
/// `root`.
#[derive(Clone)]
pub struct ExtraTree {
    /// Folder the paths given to the filters are relative to.
    pub root: PathBuf,
    /// Where the walk starts, under `root`.
    pub dirs: Vec<PathBuf>,
    /// Whether to leave a folder out, from its name.
    pub skip_dir: Arc<dyn Fn(&str) -> bool + Send + Sync>,
    /// Whether to search a file, from its path relative to `root`.
    pub accept: Arc<dyn Fn(&str) -> bool + Send + Sync>,
}

impl ExtraTree {
    fn walk_builder(&self) -> Option<WalkBuilder> {
        let mut dirs = self.dirs.iter().filter(|d| d.is_dir());
        let mut b = WalkBuilder::new(dirs.next()?);
        for d in dirs {
            b.add(d);
        }
        b.standard_filters(false).hidden(false).follow_links(false);
        let skip = self.skip_dir.clone();
        b.filter_entry(move |e| {
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            // Depth 0 is a start folder: always entered.
            e.depth() == 0 || !is_dir || !skip(&e.file_name().to_string_lossy())
        });
        Some(b)
    }
}

/// Stops a running search. Checked before each file and while matching.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// The matches of one file, sent as soon as the file is searched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FileMatches {
    /// Relative to the project root, `/`-separated.
    pub path: String,
    /// In line order.
    pub lines: Vec<LineMatch>,
}

/// One line with at least one match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LineMatch {
    /// 1-based.
    pub line: u32,
    /// 1-based column (in characters) of the first match in the whole line.
    pub column: u32,
    /// The line without its leading whitespace, cut around the first match
    /// when long (an ellipsis marks each cut side). Invalid UTF-8 is replaced.
    pub text: String,
    /// Match ranges in `text` as `[start, end)` in UTF-16 code units, i.e.
    /// JavaScript string indices. Matches outside `text` are not listed.
    pub ranges: Vec<[u32; 2]>,
    /// Matches on the line, listed in `ranges` or not.
    pub matches: u32,
}

/// The end of a search.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SearchSummary {
    /// Files with at least one reported match.
    pub files: usize,
    /// Files read and searched.
    pub searched: usize,
    /// Matches reported (at most [`MAX_MATCHES`]).
    pub matches: usize,
    /// More matches exist than were reported.
    pub limit_reached: bool,
    /// Stopped by its [`CancelToken`]; the counts are partial.
    pub cancelled: bool,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SearchError {
    #[error("{0}")]
    Pattern(String),
    #[error("invalid glob {0}")]
    Glob(String),
}

/// A compiled query, ready to run (several times if needed).
#[derive(Debug)]
pub struct TextSearch {
    re: Option<Regex>,
    include: Option<Gitignore>,
    exclude: Option<Gitignore>,
}

/// Shared by the walker threads.
#[derive(Default)]
struct Counters {
    matches: AtomicUsize,
    files: AtomicUsize,
    searched: AtomicUsize,
    limit_reached: AtomicBool,
}

/// Hands the project's files to the search threads, fetching them from the
/// file list [`FEED_BATCH`] at a time.
struct Feed<'a> {
    next: &'a (dyn Fn(Option<&str>, usize) -> Vec<String> + Sync),
    state: Mutex<FeedState>,
}

#[derive(Default)]
struct FeedState {
    batch: std::vec::IntoIter<String>,
    /// Last path fetched.
    cursor: Option<String>,
    done: bool,
}

impl Feed<'_> {
    fn pop(&self) -> Option<String> {
        let mut s = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(p) = s.batch.next() {
                return Some(p);
            }
            if s.done {
                return None;
            }
            let batch = (self.next)(s.cursor.as_deref(), FEED_BATCH);
            match batch.last() {
                Some(last) => {
                    s.cursor = Some(last.clone());
                    s.batch = batch.into_iter();
                }
                None => s.done = true,
            }
        }
    }
}

/// Whether a file with this metadata is read: not over [`MAX_FILE_SIZE`],
/// content on disk (not a cloud placeholder).
fn readable(meta: &Metadata) -> bool {
    meta.is_file() && meta.len() <= MAX_FILE_SIZE && !crate::cloud::is_cloud_only(meta)
}

/// Reads a file of the project's list: one open, the metadata from the
/// handle (no path lookup before it). The list holds no cloud placeholder
/// (left out from directory metadata, which the watcher reports changing);
/// should one slip through, opening it does not download it (OneDrive
/// recalls on data access) and its attributes are checked before reading.
fn read_listed(path: &Path) -> Option<Vec<u8>> {
    let mut f = File::open(path).ok()?;
    let meta = f.metadata().ok()?;
    if !readable(&meta) {
        return None;
    }
    let mut buf = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0) + 1);
    f.read_to_end(&mut buf).ok()?;
    Some(buf)
}

impl TextSearch {
    /// Compiles `query` for the project at `root`. An empty pattern is
    /// valid and finds nothing.
    pub fn new(root: &Path, query: &SearchQuery) -> Result<Self, SearchError> {
        Ok(Self {
            re: compile(query)?,
            include: globs(root, &query.include)?,
            exclude: globs(root, &query.exclude)?,
        })
    }

    /// Searches the project's files (its file list, walked first if
    /// needed), in parallel, calling `on_file` (from the search threads) for
    /// each file with matches.
    pub fn run(
        &self,
        files: &ProjectFiles,
        cancel: &CancelToken,
        on_file: &(dyn Fn(FileMatches) + Sync),
    ) -> SearchSummary {
        self.run_with(files, &[], cancel, on_file)
    }

    /// Like [`TextSearch::run`], then searches the `extra` trees too, under
    /// the same match limit.
    pub fn run_with(
        &self,
        files: &ProjectFiles,
        extra: &[ExtraTree],
        cancel: &CancelToken,
        on_file: &(dyn Fn(FileMatches) + Sync),
    ) -> SearchSummary {
        let started = Instant::now();
        let counters = Counters::default();
        if self.re.is_some() && !cancel.is_cancelled() {
            self.search_list(
                files.root(),
                &|after, max| files.searchable_files(after, max),
                cancel,
                &counters,
                on_file,
            );
            for tree in extra {
                if cancel.is_cancelled() || counters.limit_reached.load(Ordering::Relaxed) {
                    break;
                }
                let Some(walk) = tree.walk_builder() else {
                    continue;
                };
                walk.build_parallel().run(|| {
                    let counters = &counters;
                    Box::new(move |entry| {
                        if cancel.is_cancelled() {
                            return WalkState::Quit;
                        }
                        match entry {
                            Ok(e) => self.visit(tree, &e, cancel, counters, on_file),
                            Err(_) => WalkState::Continue,
                        }
                    })
                });
            }
        }
        SearchSummary {
            files: counters.files.into_inner(),
            searched: counters.searched.into_inner(),
            matches: counters.matches.into_inner().min(MAX_MATCHES),
            limit_reached: counters.limit_reached.into_inner(),
            cancelled: cancel.is_cancelled(),
            duration_ms: started.elapsed().as_millis() as u64,
        }
    }

    /// Searches the files `next` lists (relative to `root`, a batch at a
    /// time after a cursor, see [`ProjectFiles::searchable_files`]) on a few
    /// threads.
    fn search_list(
        &self,
        root: &Path,
        next: &(dyn Fn(Option<&str>, usize) -> Vec<String> + Sync),
        cancel: &CancelToken,
        counters: &Counters,
        on_file: &(dyn Fn(FileMatches) + Sync),
    ) {
        let feed = Feed {
            next,
            state: Mutex::new(FeedState::default()),
        };
        let threads = std::thread::available_parallelism()
            .map_or(2, |n| n.get())
            .min(8);
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    while !cancel.is_cancelled() && !counters.limit_reached.load(Ordering::Relaxed)
                    {
                        let Some(rel) = feed.pop() else {
                            break;
                        };
                        if !self.wanted(Path::new(&rel)) {
                            continue;
                        }
                        let path = root.join(&rel);
                        let go_on = self.search_file(
                            || read_listed(&path),
                            cancel,
                            counters,
                            on_file,
                            || Some(rel),
                        );
                        if !go_on {
                            break;
                        }
                    }
                });
            }
        });
    }

    /// One entry of an extra tree's walk.
    fn visit(
        &self,
        tree: &ExtraTree,
        entry: &DirEntry,
        cancel: &CancelToken,
        counters: &Counters,
        on_file: &(dyn Fn(FileMatches) + Sync),
    ) -> WalkState {
        let Some(kind) = entry.file_type() else {
            return WalkState::Continue;
        };
        if entry.depth() == 0 {
            return WalkState::Continue;
        }
        let path = entry.path();
        // What the globs and the tree's filter see: the path relative to
        // the tree.
        let rel = match relative(&tree.root, path) {
            Some(r) => PathBuf::from(r),
            None => return WalkState::Continue,
        };
        if kind.is_dir() {
            let skip = self
                .exclude
                .as_ref()
                .is_some_and(|g| g.matched(&rel, true).is_ignore());
            return if skip {
                WalkState::Skip
            } else {
                WalkState::Continue
            };
        }
        if !kind.is_file() || is_binary_name(path) || !self.wanted(&rel) {
            return WalkState::Continue;
        }
        if !(tree.accept)(&rel.to_string_lossy().replace('\\', "/")) {
            return WalkState::Continue;
        }
        let Ok(meta) = entry.metadata() else {
            return WalkState::Continue;
        };
        let shown = || path.to_str().map(|p| p.replace('\\', "/"));
        // Directory metadata: a placeholder is never opened.
        if !readable(&meta) {
            return WalkState::Continue;
        }
        let read = || std::fs::read(path).ok();
        if self.search_file(read, cancel, counters, on_file, shown) {
            WalkState::Continue
        } else {
            WalkState::Quit
        }
    }

    /// Reads one file with `read` (`None`: skipped) and searches it,
    /// sending its matches under the path `shown` gives. `false` once the
    /// match limit is reached: the search stops.
    fn search_file(
        &self,
        read: impl FnOnce() -> Option<Vec<u8>>,
        cancel: &CancelToken,
        counters: &Counters,
        on_file: &(dyn Fn(FileMatches) + Sync),
        shown: impl FnOnce() -> Option<String>,
    ) -> bool {
        let before = counters.matches.load(Ordering::Relaxed);
        if before >= MAX_MATCHES {
            counters.limit_reached.store(true, Ordering::Relaxed);
            return false;
        }
        let Some(buf) = read() else {
            return true;
        };
        counters.searched.fetch_add(1, Ordering::Relaxed);
        // One more than the budget, to know whether the limit is reached.
        let Some((mut lines, found)) = self.search_bytes(&buf, MAX_MATCHES - before + 1, cancel)
        else {
            return true;
        };
        if found == 0 || cancel.is_cancelled() {
            return true;
        }
        let prev = counters.matches.fetch_add(found, Ordering::Relaxed);
        if prev >= MAX_MATCHES {
            counters.limit_reached.store(true, Ordering::Relaxed);
            return false;
        }
        let allowed = MAX_MATCHES - prev;
        let full = found > allowed;
        if full {
            truncate(&mut lines, allowed);
            counters.limit_reached.store(true, Ordering::Relaxed);
        }
        let Some(shown) = shown() else {
            return true;
        };
        counters.files.fetch_add(1, Ordering::Relaxed);
        on_file(FileMatches { path: shown, lines });
        !full
    }

    /// Whether the include / exclude globs let the file through.
    fn wanted(&self, path: &Path) -> bool {
        if let Some(g) = &self.include
            && !g.matched_path_or_any_parents(path, false).is_ignore()
        {
            return false;
        }
        !self
            .exclude
            .as_ref()
            .is_some_and(|g| g.matched_path_or_any_parents(path, false).is_ignore())
    }

    /// Searches a file's content: the matching lines and the number of
    /// matches, stopping after `limit` matches. `None` for a binary file or
    /// when cancelled.
    fn search_bytes(
        &self,
        buf: &[u8],
        limit: usize,
        cancel: &CancelToken,
    ) -> Option<(Vec<LineMatch>, usize)> {
        let re = self.re.as_ref()?;
        let decoded;
        let hay: &[u8] = if let Some(rest) = buf.strip_prefix(&[0xFF, 0xFE]) {
            decoded = utf16(rest, u16::from_le_bytes);
            decoded.as_bytes()
        } else if let Some(rest) = buf.strip_prefix(&[0xFE, 0xFF]) {
            decoded = utf16(rest, u16::from_be_bytes);
            decoded.as_bytes()
        } else {
            buf.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(buf)
        };
        if hay.contains(&0) {
            return None;
        }

        let mut out = Vec::new();
        let mut found = 0;
        // Line of the last match.
        let mut cur: Option<OpenLine> = None;
        let mut line_no = 1u32;
        let mut line_start = 0;
        let mut scanned = 0;
        for m in re.find_iter(hay) {
            if m.is_empty() {
                continue;
            }
            if cancel.is_cancelled() {
                return None;
            }
            let seg = &hay[scanned..m.start()];
            let newlines = seg.iter().filter(|&&b| b == b'\n').count();
            if newlines > 0 {
                line_no += newlines as u32;
                line_start = scanned + seg.iter().rposition(|&b| b == b'\n').unwrap_or(0) + 1;
            }
            scanned = m.start();
            if cur.as_ref().is_some_and(|l| l.no != line_no)
                && let Some(l) = cur.take()
            {
                out.push(l.finish(hay));
            }
            let line = cur.get_or_insert_with(|| OpenLine {
                no: line_no,
                start: line_start,
                end: hay[m.start()..]
                    .iter()
                    .position(|&b| b == b'\n')
                    .map_or(hay.len(), |i| m.start() + i),
                ranges: Vec::new(),
            });
            // A match running over the end of the line is cut there.
            let end = m.end().min(line.end);
            line.ranges.push((m.start() - line.start, end - line.start));
            found += 1;
            if found >= limit {
                break;
            }
        }
        if let Some(l) = cur {
            out.push(l.finish(hay));
        }
        Some((out, found))
    }
}

/// A line with matches, while its file is searched.
struct OpenLine {
    no: u32,
    /// Byte range in the file, `\n` excluded.
    start: usize,
    end: usize,
    /// Match byte ranges, relative to `start`.
    ranges: Vec<(usize, usize)>,
}

impl OpenLine {
    fn finish(self, hay: &[u8]) -> LineMatch {
        preview(self.no, &hay[self.start..self.end], &self.ranges)
    }
}

fn compile(q: &SearchQuery) -> Result<Option<Regex>, SearchError> {
    if q.pattern.is_empty() {
        return Ok(None);
    }
    let base = if q.regex {
        q.pattern.clone()
    } else {
        regex::escape(&q.pattern)
    };
    let pattern = if q.whole_word {
        // Like ripgrep -w: no word character right before or after.
        format!(r"\b{{start-half}}(?:{base})\b{{end-half}}")
    } else {
        base
    };
    RegexBuilder::new(&pattern)
        .case_insensitive(!q.match_case)
        .multi_line(true)
        .crlf(true)
        .build()
        .map(Some)
        .map_err(|e| SearchError::Pattern(e.to_string()))
}

fn globs(root: &Path, entries: &[String]) -> Result<Option<Gitignore>, SearchError> {
    let mut b = GitignoreBuilder::new(root);
    let _ = b.case_insensitive(cfg!(windows));
    let mut any = false;
    for g in entries.iter().flat_map(|e| e.split(',')) {
        let g = g.trim();
        if g.is_empty() {
            continue;
        }
        b.add_line(None, g)
            .map_err(|e| SearchError::Glob(format!("{g:?}: {e}")))?;
        any = true;
    }
    if !any {
        return Ok(None);
    }
    b.build()
        .map(Some)
        .map_err(|e| SearchError::Glob(e.to_string()))
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    Some(rel.to_str()?.replace('\\', "/"))
}

fn utf16(bytes: &[u8], word: fn([u8; 2]) -> u16) -> String {
    let units = bytes.as_chunks::<2>().0.iter().map(|c| word(*c));
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// Keeps the first `keep` matches.
fn truncate(lines: &mut Vec<LineMatch>, keep: usize) {
    let mut left = keep as u32;
    lines.retain_mut(|l| {
        if left == 0 {
            return false;
        }
        if l.matches > left {
            l.matches = left;
            l.ranges.truncate(left as usize);
        }
        left -= l.matches;
        true
    });
}

/// Moves `i` back to the start of a UTF-8 character.
fn floor_char(s: &[u8], mut i: usize) -> usize {
    while i > 0 && i < s.len() && s[i] & 0xC0 == 0x80 {
        i -= 1;
    }
    i
}

/// For each byte offset of `s` (and its end), the UTF-16 offset in
/// `String::from_utf8_lossy(s)`.
fn utf16_offsets(s: &[u8]) -> Vec<u32> {
    let mut table = Vec::with_capacity(s.len() + 1);
    let mut cur = 0u32;
    for chunk in s.utf8_chunks() {
        for c in chunk.valid().chars() {
            table.extend(std::iter::repeat_n(cur, c.len_utf8()));
            cur += c.len_utf16() as u32;
        }
        if !chunk.invalid().is_empty() {
            // One U+FFFD for the whole invalid sequence.
            table.extend(std::iter::repeat_n(cur, chunk.invalid().len()));
            cur += 1;
        }
    }
    table.push(cur);
    table
}

const ELLIPSIS: char = '…';

/// The displayed form of a line (`\n` excluded) with match byte ranges.
fn preview(line_no: u32, line: &[u8], ranges: &[(usize, usize)]) -> LineMatch {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let first = ranges.first().map_or(0, |r| r.0).min(line.len());
    let lead = line
        .iter()
        .take_while(|b| b.is_ascii_whitespace())
        .count()
        .min(first);
    let mut start = lead;
    if line.len() - lead > PREVIEW_BYTES && first > lead + PREVIEW_CONTEXT {
        start = floor_char(line, first - PREVIEW_CONTEXT);
    }
    let end = floor_char(line, (start + PREVIEW_BYTES).min(line.len()));
    let shown = &line[start..end];

    let mut text = String::with_capacity(shown.len() + 6);
    let mut prefix = 0;
    if start > lead {
        text.push(ELLIPSIS);
        prefix = ELLIPSIS.len_utf16() as u32;
    }
    text.push_str(&String::from_utf8_lossy(shown));
    if end < line.len() {
        text.push(ELLIPSIS);
    }

    let table = utf16_offsets(shown);
    let out_ranges = ranges
        .iter()
        .filter_map(|&(s, e)| {
            let (s, e) = (s.max(start), e.min(end));
            (s < e).then(|| [prefix + table[s - start], prefix + table[e - start]])
        })
        .collect();
    LineMatch {
        line: line_no,
        column: String::from_utf8_lossy(&line[..first]).chars().count() as u32 + 1,
        text,
        ranges: out_ranges,
        matches: ranges.len() as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::Mutex;

    fn q(pattern: &str) -> SearchQuery {
        SearchQuery {
            pattern: pattern.into(),
            ..SearchQuery::default()
        }
    }

    /// Matches of `query` in `content`, as (line, text, matched substrings).
    fn find(query: &SearchQuery, content: &str) -> Vec<(u32, String, Vec<String>)> {
        let s = TextSearch::new(Path::new("/"), query).unwrap();
        let (lines, _) = s
            .search_bytes(content.as_bytes(), usize::MAX, &CancelToken::new())
            .unwrap();
        lines
            .into_iter()
            .map(|l| {
                let units: Vec<u16> = l.text.encode_utf16().collect();
                let hits = l
                    .ranges
                    .iter()
                    .map(|[a, b]| String::from_utf16(&units[*a as usize..*b as usize]).unwrap())
                    .collect();
                (l.line, l.text, hits)
            })
            .collect()
    }

    fn hits(query: &SearchQuery, content: &str) -> Vec<String> {
        find(query, content)
            .into_iter()
            .flat_map(|(_, _, h)| h)
            .collect()
    }

    #[test]
    fn literal_ignores_case_by_default_and_escapes_regex_syntax() {
        assert_eq!(hits(&q("foo"), "Foo foo FOO"), ["Foo", "foo", "FOO"]);
        assert_eq!(hits(&q("a.b"), "axb a.b"), ["a.b"]);
        assert_eq!(hits(&q("(x)"), "(x) x"), ["(x)"]);
    }

    #[test]
    fn match_case() {
        let query = SearchQuery {
            match_case: true,
            ..q("Foo")
        };
        assert_eq!(hits(&query, "Foo foo FOO"), ["Foo"]);
    }

    #[test]
    fn regex_patterns() {
        let query = SearchQuery {
            regex: true,
            ..q(r"U(CLASS|STRUCT)\(")
        };
        assert_eq!(
            hits(&query, "UCLASS()\nUSTRUCT(BlueprintType)\nUENUM()"),
            ["UCLASS(", "USTRUCT("]
        );
        let anchored = SearchQuery {
            regex: true,
            ..q("^b")
        };
        assert_eq!(find(&anchored, "ab\r\nbc\nb")[0].0, 2);
        assert!(matches!(
            TextSearch::new(
                Path::new("/"),
                &SearchQuery {
                    regex: true,
                    ..q("(a")
                }
            ),
            Err(SearchError::Pattern(_))
        ));
    }

    #[test]
    fn whole_word() {
        let query = SearchQuery {
            whole_word: true,
            ..q("foo")
        };
        assert_eq!(
            hits(&query, "foo foobar barfoo foo.bar _foo (foo)"),
            ["foo", "foo", "foo"]
        );
        // Like ripgrep -w, a pattern starting with a non-word character works.
        let arrow = SearchQuery {
            whole_word: true,
            ..q("->x")
        };
        assert_eq!(hits(&arrow, "a ->x b ->xy"), ["->x"]);
        // Non-ASCII letters are word characters.
        let ete = SearchQuery {
            whole_word: true,
            ..q("t")
        };
        assert!(hits(&ete, "été").is_empty());
    }

    #[test]
    fn lines_columns_and_crlf() {
        let r = find(&q("x"), "a\r\n\r\n  b x x\r\nx");
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].0, r[0].1.as_str()), (3, "b x x"));
        assert_eq!(r[0].2, ["x", "x"]);
        assert_eq!((r[1].0, r[1].1.as_str()), (4, "x"));
        let s = TextSearch::new(Path::new("/"), &q("x")).unwrap();
        let (lines, n) = s.search_bytes(b"  ab x", 10, &CancelToken::new()).unwrap();
        assert_eq!((n, lines[0].column), (1, 6));
    }

    #[test]
    fn offsets_are_utf16_for_non_ascii_lines() {
        let s = TextSearch::new(Path::new("/"), &q("café")).unwrap();
        let (lines, _) = s
            .search_bytes("  // été: café = 1".as_bytes(), 10, &CancelToken::new())
            .unwrap();
        assert_eq!(lines[0].text, "// été: café = 1");
        assert_eq!(lines[0].ranges, [[8, 12]]);
        assert_eq!(lines[0].column, 11);
        // An astral character is two UTF-16 units.
        let s = TextSearch::new(Path::new("/"), &q("x")).unwrap();
        let (lines, _) = s
            .search_bytes("😀 x".as_bytes(), 10, &CancelToken::new())
            .unwrap();
        assert_eq!(lines[0].ranges, [[3, 4]]);
        // Invalid UTF-8 becomes one U+FFFD.
        let (lines, _) = s
            .search_bytes(b"a\xFF\xFEx", 10, &CancelToken::new())
            .unwrap();
        assert_eq!(lines[0].text, "a\u{FFFD}\u{FFFD}x");
        assert_eq!(lines[0].ranges, [[3, 4]]);
    }

    #[test]
    fn long_lines_are_cut_around_the_match() {
        let line = format!("{}needle{}", "é".repeat(500), "z".repeat(500));
        let r = find(&q("needle"), &line);
        let text = &r[0].1;
        assert!(text.starts_with('…') && text.ends_with('…'));
        assert!(text.len() <= PREVIEW_BYTES + 6);
        assert_eq!(r[0].2, ["needle"]);
    }

    #[test]
    fn utf16_files_with_a_bom_are_searched() {
        let mut bytes = vec![0xFF, 0xFE];
        for u in "Key=Valeur été\r\n".encode_utf16() {
            bytes.extend(u.to_le_bytes());
        }
        let s = TextSearch::new(Path::new("/"), &q("été")).unwrap();
        let (lines, n) = s.search_bytes(&bytes, 10, &CancelToken::new()).unwrap();
        assert_eq!(n, 1);
        assert_eq!(lines[0].text, "Key=Valeur été");
    }

    #[test]
    fn binary_content_is_skipped() {
        let s = TextSearch::new(Path::new("/"), &q("x")).unwrap();
        assert!(s.search_bytes(b"x\0x", 10, &CancelToken::new()).is_none());
    }

    // ------------------------------------------------------ whole search

    fn project(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for (p, content) in files {
            let p = t.path().join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, content).unwrap();
        }
        t
    }

    fn run(
        t: &tempfile::TempDir,
        query: &SearchQuery,
        cancel: &CancelToken,
    ) -> (Vec<FileMatches>, SearchSummary) {
        let ex = ProjectFiles::new(t.path(), &[], &[]);
        let s = TextSearch::new(t.path(), query).unwrap();
        let found = Mutex::new(Vec::new());
        let summary = s.run(&ex, cancel, &|f| found.lock().unwrap().push(f));
        let mut found = found.into_inner().unwrap();
        found.sort_by(|a, b| a.path.cmp(&b.path));
        (found, summary)
    }

    fn paths(found: &[FileMatches]) -> Vec<&str> {
        found.iter().map(|f| f.path.as_str()).collect()
    }

    #[test]
    fn walks_the_project_with_its_exclusions() {
        let t = project(&[
            ("Source/A.cpp", b"int needle;\nneedle();"),
            ("Source/Sub/B.h", b"// needle"),
            ("Intermediate/Gen.cpp", b"needle"),
            ("ignored.txt", b"needle"),
            (".gitignore", b"ignored.txt"),
            ("C.txt", b"nothing"),
        ]);
        let (found, summary) = run(&t, &q("needle"), &CancelToken::new());
        assert_eq!(paths(&found), ["Source/A.cpp", "Source/Sub/B.h"]);
        assert_eq!(found[0].lines.len(), 2);
        assert_eq!(summary.files, 2);
        assert_eq!(summary.matches, 3);
        assert!(!summary.limit_reached && !summary.cancelled);
    }

    /// A search over the project and an engine-like tree next to it.
    fn run_with_extra(
        project_dir: &tempfile::TempDir,
        engine: &tempfile::TempDir,
        query: &SearchQuery,
    ) -> (Vec<FileMatches>, SearchSummary) {
        let ex = ProjectFiles::new(project_dir.path(), &[], &[]);
        let s = TextSearch::new(project_dir.path(), query).unwrap();
        let tree = ExtraTree {
            root: engine.path().to_path_buf(),
            dirs: vec![engine.path().join("Engine/Source")],
            skip_dir: Arc::new(|name| name.eq_ignore_ascii_case("Private")),
            accept: Arc::new(|rel| rel.contains("/Public/")),
        };
        let found = Mutex::new(Vec::new());
        let summary = s.run_with(&ex, &[tree], &CancelToken::new(), &|f| {
            found.lock().unwrap().push(f)
        });
        let mut found = found.into_inner().unwrap();
        found.sort_by(|a, b| a.path.cmp(&b.path));
        (found, summary)
    }

    #[test]
    fn extra_trees_are_searched_with_absolute_paths_and_their_own_filters() {
        let project_dir = project(&[("Source/A.cpp", b"needle")]);
        let engine = project(&[
            ("Engine/Source/Core/Public/Guid.h", b"needle"),
            ("Engine/Source/Core/Private/Hidden.h", b"needle"),
            ("Engine/Source/Core/Misc/NotPublic.h", b"needle"),
            ("Engine/Content/Public/Other.h", b"needle"),
        ]);
        let (found, summary) = run_with_extra(&project_dir, &engine, &q("needle"));
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[1].path, "Source/A.cpp");
        let engine_hit = &found[0].path;
        assert!(engine_hit.ends_with("Engine/Source/Core/Public/Guid.h"));
        assert!(Path::new(engine_hit).is_absolute(), "{engine_hit}");
        assert!(!engine_hit.contains('\\'));
        assert_eq!((summary.files, summary.matches), (2, 2));
    }

    #[test]
    fn the_query_globs_apply_to_extra_trees_by_relative_path() {
        let project_dir = project(&[("Source/A.cpp", b"needle")]);
        let engine = project(&[
            ("Engine/Source/Core/Public/Guid.h", b"needle"),
            ("Engine/Source/Core/Public/Guid.cpp", b"needle"),
        ]);
        let only_h = SearchQuery {
            include: vec!["*.h".into()],
            ..q("needle")
        };
        let (found, _) = run_with_extra(&project_dir, &engine, &only_h);
        assert_eq!(found.len(), 1);
        assert!(found[0].path.ends_with("Guid.h"));
        let not_core = SearchQuery {
            exclude: vec!["Engine/Source/Core/".into()],
            ..q("needle")
        };
        let (found, _) = run_with_extra(&project_dir, &engine, &not_core);
        assert_eq!(paths(&found), ["Source/A.cpp"]);
    }

    #[test]
    fn extra_trees_that_do_not_exist_are_skipped() {
        let project_dir = project(&[("Source/A.cpp", b"needle")]);
        let engine = tempfile::tempdir().unwrap();
        let (found, summary) = run_with_extra(&project_dir, &engine, &q("needle"));
        assert_eq!(paths(&found), ["Source/A.cpp"]);
        assert_eq!(summary.files, 1);
    }

    #[test]
    fn include_and_exclude_globs() {
        let t = project(&[
            ("Source/A.cpp", b"needle"),
            ("Source/A.h", b"needle"),
            ("Source/Private/B.cpp", b"needle"),
            ("Docs/readme.md", b"needle"),
        ]);
        let include = SearchQuery {
            include: vec!["*.cpp, *.h".into()],
            ..q("needle")
        };
        let (found, _) = run(&t, &include, &CancelToken::new());
        assert_eq!(
            paths(&found),
            ["Source/A.cpp", "Source/A.h", "Source/Private/B.cpp"]
        );
        let both = SearchQuery {
            include: vec!["Source/".into()],
            exclude: vec!["Private/".into(), "*.h".into()],
            ..q("needle")
        };
        let (found, _) = run(&t, &both, &CancelToken::new());
        assert_eq!(paths(&found), ["Source/A.cpp"]);
        assert!(matches!(
            TextSearch::new(
                t.path(),
                &SearchQuery {
                    include: vec!["{a,b".into()],
                    ..q("x")
                }
            ),
            Err(SearchError::Glob(_))
        ));
    }

    #[test]
    fn binary_and_large_files_are_skipped() {
        let mut big = b"needle\n".to_vec();
        big.resize(MAX_FILE_SIZE as usize + 1, b'a');
        let t = project(&[
            ("a.txt", b"needle"),
            // Binary by extension: not even read.
            ("Content/Map.umap", b"needle"),
            // Binary by content.
            ("Content/data.raw", b"\x00\x01needle"),
            ("big.txt", &big),
        ]);
        let (found, summary) = run(&t, &q("needle"), &CancelToken::new());
        assert_eq!(paths(&found), ["a.txt"]);
        assert_eq!(summary.searched, 2);
    }

    #[test]
    fn stops_at_the_match_limit() {
        let many = "x\n".repeat(4_000);
        let t = project(&[
            ("a.txt", many.as_bytes()),
            ("b.txt", many.as_bytes()),
            ("c.txt", many.as_bytes()),
        ]);
        let (found, summary) = run(&t, &q("x"), &CancelToken::new());
        let listed: u32 = found.iter().flat_map(|f| &f.lines).map(|l| l.matches).sum();
        assert_eq!(listed as usize, MAX_MATCHES);
        assert_eq!(summary.matches, MAX_MATCHES);
        assert!(summary.limit_reached);

        // Exactly at the limit is not over it.
        let exact = "x\n".repeat(5_000);
        let t = project(&[("a.txt", exact.as_bytes()), ("b.txt", exact.as_bytes())]);
        let (_, summary) = run(&t, &q("x"), &CancelToken::new());
        assert_eq!(summary.matches, MAX_MATCHES);
        assert!(!summary.limit_reached);
    }

    #[test]
    fn a_cancelled_search_stops() {
        let files: Vec<(String, &[u8])> = (0..300)
            .map(|i| (format!("d{}/f{i}.txt", i % 7), b"needle".as_slice()))
            .collect();
        let refs: Vec<(&str, &[u8])> = files.iter().map(|(p, c)| (p.as_str(), *c)).collect();
        let t = project(&refs);

        let cancel = CancelToken::new();
        cancel.cancel();
        let (found, summary) = run(&t, &q("needle"), &cancel);
        assert!(found.is_empty());
        assert!(summary.cancelled);

        // Cancelled by the first result: the walk stops early.
        let ex = ProjectFiles::new(t.path(), &[], &[]);
        let s = TextSearch::new(t.path(), &q("needle")).unwrap();
        let cancel = CancelToken::new();
        let count = AtomicUsize::new(0);
        let summary = s.run(&ex, &cancel, &|_| {
            count.fetch_add(1, Ordering::Relaxed);
            cancel.cancel();
        });
        assert!(summary.cancelled);
        assert!(count.into_inner() < 50);
    }

    #[test]
    fn an_empty_pattern_finds_nothing() {
        let t = project(&[("a.txt", b"x")]);
        let (found, summary) = run(&t, &q(""), &CancelToken::new());
        assert!(found.is_empty());
        assert_eq!(summary.searched, 0);
    }

    fn search(files: &ProjectFiles, pattern: &str) -> (Vec<String>, SearchSummary) {
        let s = TextSearch::new(files.root(), &q(pattern)).unwrap();
        let found = Mutex::new(Vec::new());
        let summary = s.run(files, &CancelToken::new(), &|f| {
            found.lock().unwrap().push(f.path)
        });
        let mut found = found.into_inner().unwrap();
        found.sort();
        (found, summary)
    }

    fn eventually(what: &str, f: impl Fn() -> bool) {
        let end = Instant::now() + std::time::Duration::from_secs(10);
        while !f() {
            assert!(Instant::now() < end, "timed out waiting for: {what}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn the_file_list_serves_search_with_fuzzy_excluded_files_and_without_binaries() {
        let t = project(&[
            ("Source/A.cpp", b"needle"),
            ("Content/Data/table.json", b"needle"),
            ("Content/Hero.uasset", b"needle"),
            ("Content/Icon.png", b"needle"),
            ("Docs/notes.txt", b"needle"),
        ]);
        let fuzzy = vec!["*.uasset".to_string(), "Content/".to_string()];
        let files = ProjectFiles::new(t.path(), &[], &fuzzy);
        assert!(!files.is_fuzzy_list_ready());
        let (found, summary) = search(&files, "needle");
        assert_eq!(
            found,
            ["Content/Data/table.json", "Docs/notes.txt", "Source/A.cpp"],
            "left out of Ctrl+P only, still searched"
        );
        assert_eq!(summary.searched, 3, "binary extensions are never read");
        assert!(files.is_fuzzy_list_ready(), "built by the first search");
        assert!(files.is_watching());
        // One list: Ctrl+P sees its own files from it.
        let mut fuzzy_paths = files.with_fuzzy_list(|l| l.paths());
        fuzzy_paths.sort();
        assert_eq!(fuzzy_paths, ["Docs/notes.txt", "Source/A.cpp"]);
        files.close();
        assert!(!files.is_fuzzy_list_ready(), "dropped with the project");
    }

    #[test]
    fn the_watcher_keeps_the_searched_files_up_to_date() {
        let t = project(&[("Source/A.cpp", b"needle")]);
        let files = ProjectFiles::new(t.path(), &[], &[]);
        assert_eq!(search(&files, "needle").0, ["Source/A.cpp"]);
        let listed = |rel: &str| files.searchable_files(None, 1000).iter().any(|p| p == rel);

        let b = t.path().join("Source/B.h");
        fs::write(&b, "needle").unwrap();
        eventually("created file listed", || listed("Source/B.h"));
        assert_eq!(search(&files, "needle").0, ["Source/A.cpp", "Source/B.h"]);

        fs::remove_file(t.path().join("Source/A.cpp")).unwrap();
        eventually("removed file dropped", || !listed("Source/A.cpp"));
        assert_eq!(search(&files, "needle").0, ["Source/B.h"]);

        // An ignore file edited: the list is walked again.
        fs::write(t.path().join(".gitignore"), "*.h\n").unwrap();
        eventually("rescan", || !listed("Source/B.h"));
        assert!(search(&files, "needle").0.is_empty());
    }
}

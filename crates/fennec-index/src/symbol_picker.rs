//! Go to symbol (Ctrl+T) and the file outline (Ctrl+Shift+O).
//!
//! A [`SymbolPicker`] is the matching state of one open Ctrl+T picker: the
//! qualified names of the project's symbols, kept only while it is open.
//! Details (file, line) are read from the database for the few results
//! shown, not kept for every symbol.

use crate::indexer::{Index, lock};
use crate::query::SymbolHit;
use crate::store::kind_of;
use crate::symbols::{Symbol, SymbolKind};
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// Results shown by the picker.
pub const MAX_SYMBOL_RESULTS: usize = 50;

struct Entry {
    id: i64,
    /// In the engine's database rather than the project's.
    engine: bool,
    name: Box<str>,
    /// Characters of a non-ASCII name, as `nucleo` wants them.
    chars: Option<Box<[char]>>,
    /// Types and namespaces first, enum values and macros last.
    rank: u8,
}

impl Entry {
    fn haystack(&self) -> Utf32Str<'_> {
        match &self.chars {
            Some(c) => Utf32Str::Unicode(c),
            None => Utf32Str::Ascii(self.name.as_bytes()),
        }
    }
}

fn kind_rank(kind: SymbolKind) -> u8 {
    match kind {
        SymbolKind::Class
        | SymbolKind::Struct
        | SymbolKind::Union
        | SymbolKind::Enum
        | SymbolKind::Interface
        | SymbolKind::Namespace => 0,
        SymbolKind::Function | SymbolKind::Method => 1,
        SymbolKind::Typedef => 2,
        SymbolKind::Field | SymbolKind::Property => 3,
        SymbolKind::Macro => 4,
        SymbolKind::EnumValue => 5,
    }
}

/// A symbol found by Ctrl+T.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolMatch {
    pub hit: SymbolHit,
    /// Matched character positions in the qualified name (for highlighting).
    pub indices: Vec<u32>,
}

/// Matching state of one open Ctrl+T picker. Drop it when the picker closes.
pub struct SymbolPicker {
    entries: Vec<Entry>,
    matcher: Matcher,
}

impl std::fmt::Debug for SymbolPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SymbolPicker")
            .field("symbols", &self.entries.len())
            .finish()
    }
}

impl SymbolPicker {
    /// Number of symbols searched.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Ids of the best matches for `query` on the qualified name, with the
    /// matched positions. Fzf syntax, smart case. An empty query matches
    /// nothing (the picker waits for the user to type).
    fn search(&mut self, query: &str, limit: usize) -> Vec<(i64, bool, Vec<u32>)> {
        let query = query.trim();
        if query.is_empty() {
            return Vec::new();
        }
        let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
        let mut scored: Vec<(u32, usize)> = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            if let Some(score) = pattern.score(e.haystack(), &mut self.matcher) {
                scored.push((score, i));
            }
        }
        let entries = &self.entries;
        let order = |a: &(u32, usize), b: &(u32, usize)| -> Ordering {
            let (ea, eb) = (&entries[a.1], &entries[b.1]);
            b.0.cmp(&a.0)
                .then(ea.engine.cmp(&eb.engine))
                .then(ea.rank.cmp(&eb.rank))
                .then(ea.name.len().cmp(&eb.name.len()))
                .then(ea.name.cmp(&eb.name))
                .then(ea.id.cmp(&eb.id))
        };
        if scored.len() > limit && limit > 0 {
            scored.select_nth_unstable_by(limit - 1, order);
        }
        scored.truncate(limit);
        scored.sort_by(order);
        let mut indices = Vec::new();
        scored
            .into_iter()
            .map(|(_, i)| {
                let e = &self.entries[i];
                indices.clear();
                pattern.indices(e.haystack(), &mut self.matcher, &mut indices);
                indices.sort_unstable();
                indices.dedup();
                (e.id, e.engine, indices.clone())
            })
            .collect()
    }
}

/// A symbol of a file's outline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineEntry {
    pub symbol: Symbol,
    /// How many of its enclosing scopes are in the same file.
    pub depth: u32,
    /// The name with the scopes that are not shown by indentation:
    /// `Bar` under its class, `AFoo::Bar` for a method defined out of class.
    pub label: String,
}

/// Byte offsets where the scope separators (`::` or `.`) of `container` start.
fn scope_ends(container: &str) -> Vec<usize> {
    let bytes = container.as_bytes();
    let mut ends = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'.' {
            ends.push(i);
        } else if bytes[i] == b':' && bytes.get(i + 1) == Some(&b':') {
            ends.push(i);
            i += 1;
        }
        i += 1;
    }
    ends
}

/// Outline of `symbols` (in file order): nesting by the scopes defined in
/// the same file.
pub fn outline_of(symbols: Vec<Symbol>) -> Vec<OutlineEntry> {
    let scopes: HashSet<&str> = symbols
        .iter()
        .filter(|s| {
            matches!(
                s.kind,
                SymbolKind::Class
                    | SymbolKind::Struct
                    | SymbolKind::Union
                    | SymbolKind::Enum
                    | SymbolKind::Interface
                    | SymbolKind::Namespace
            )
        })
        .map(|s| s.qualified_name.as_str())
        .collect();
    let entries: Vec<(u32, String)> = symbols
        .iter()
        .map(|s| {
            let mut depth = 0;
            let mut deepest = 0;
            // Each prefix of the container that ends before a separator
            // (`::` in C++, `.` in C#), then the container itself.
            let mut prefixes = scope_ends(&s.container);
            prefixes.push(s.container.len());
            for end in prefixes {
                if end > 0 && scopes.contains(&s.container[..end]) {
                    depth += 1;
                    deepest = end;
                }
            }
            let label = if deepest == 0 {
                s.qualified_name.clone()
            } else {
                // Skip the scope and the separator after it.
                let rest = &s.qualified_name[deepest..];
                rest.strip_prefix("::")
                    .or_else(|| rest.strip_prefix('.'))
                    .unwrap_or(rest)
                    .to_string()
            };
            (depth, label)
        })
        .collect();
    symbols
        .into_iter()
        .zip(entries)
        .map(|(symbol, (depth, label))| OutlineEntry {
            symbol,
            depth,
            label,
        })
        .collect()
}

/// One row of the symbols snapshot: id, qualified name, kind, is definition, file.
type SymbolRow = (i64, String, SymbolKind, bool, String);

impl Index {
    /// Snapshot of the project's symbols for a Ctrl+T picker. A declaration
    /// that has a definition is left out (one row per thing; Alt+O goes to
    /// the other file).
    pub fn symbol_picker(&self) -> SymbolPicker {
        let mut rows: Vec<(bool, SymbolRow)> = self
            .snapshot_rows()
            .into_iter()
            .map(|r| (false, r))
            .collect();
        if let Some(engine) = self.engine() {
            rows.extend(engine.snapshot_rows().into_iter().map(|r| (true, r)));
        }
        // One entry per (name, kind): the definition if there is one, else
        // the first declaration; the shortest path decides between equals,
        // and the project wins over the engine.
        type Best = (i64, bool, String, bool);
        let mut best: HashMap<(String, SymbolKind), Best> = HashMap::new();
        for (engine, (id, name, kind, def, path)) in rows {
            match best.entry((name, kind)) {
                std::collections::hash_map::Entry::Vacant(v) => {
                    v.insert((id, def, path, engine));
                }
                std::collections::hash_map::Entry::Occupied(mut o) => {
                    let (_, cur_def, cur_path, cur_engine) = o.get();
                    let better = if engine != *cur_engine {
                        !engine
                    } else {
                        (def && !cur_def)
                            || (def == *cur_def && (path.len(), &path) < (cur_path.len(), cur_path))
                    };
                    if better {
                        o.insert((id, def, path, engine));
                    }
                }
            }
        }
        let mut entries: Vec<Entry> = best
            .into_iter()
            .map(|((name, kind), (id, _, _, engine))| Entry {
                id,
                engine,
                chars: (!name.is_ascii())
                    .then(|| nucleo_matcher::chars::graphemes(&name).collect()),
                name: name.into(),
                rank: kind_rank(kind),
            })
            .collect();
        entries.sort_unstable_by(|a, b| {
            a.name
                .cmp(&b.name)
                .then(a.engine.cmp(&b.engine))
                .then(a.id.cmp(&b.id))
        });
        SymbolPicker {
            entries,
            matcher: Matcher::new(Config::DEFAULT),
        }
    }

    /// Every symbol of this database: id, qualified name, kind, is
    /// definition, file.
    fn snapshot_rows(&self) -> Vec<SymbolRow> {
        let conn = lock(&self.inner.reader);
        let run = || -> rusqlite::Result<Vec<SymbolRow>> {
            let mut stmt = conn.prepare(
                "SELECT s.id, s.qualified_name, s.kind, s.is_definition, f.path
                 FROM symbols s JOIN files f ON f.id = s.file_id",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    kind_of(&r.get::<_, String>(2)?),
                    r.get(3)?,
                    r.get(4)?,
                ))
            })?;
            rows.collect()
        };
        run().unwrap_or_else(|e| {
            log::warn!("index query failed: {e}");
            Vec::new()
        })
    }

    /// The best symbols for `query` in `picker`, at most `limit`.
    pub fn search_symbols(
        &self,
        picker: &mut SymbolPicker,
        query: &str,
        limit: usize,
    ) -> Vec<SymbolMatch> {
        let found = picker.search(query, limit);
        let engine = self.engine();
        found
            .into_iter()
            // A symbol removed since the snapshot is skipped.
            .filter_map(|(id, from_engine, indices)| {
                let hit = if from_engine {
                    let mut hit = engine.as_ref()?.symbol_by_id(id)?;
                    hit.engine = true;
                    hit
                } else {
                    self.symbol_by_id(id)?
                };
                Some(SymbolMatch { hit, indices })
            })
            .collect()
    }

    fn symbol_by_id(&self, id: i64) -> Option<SymbolHit> {
        let conn = lock(&self.inner.reader);
        let mut stmt = conn
            .prepare_cached(
                "SELECT f.path, s.name, s.qualified_name, s.kind, s.container, s.line, s.col, s.is_definition, s.end_line
                 FROM symbols s JOIN files f ON f.id = s.file_id WHERE s.id = ?1",
            )
            .ok()?;
        stmt.query_row([id], |r| {
            Ok(SymbolHit {
                engine: false,
                file: r.get(0)?,
                symbol: Symbol {
                    name: r.get(1)?,
                    qualified_name: r.get(2)?,
                    kind: kind_of(&r.get::<_, String>(3)?),
                    container: r.get(4)?,
                    line: r.get(5)?,
                    column: r.get(6)?,
                    is_definition: r.get(7)?,
                    end_line: r.get(8)?,
                },
            })
        })
        .ok()
    }

    /// The symbols of a file in file order, nested by the scopes defined in
    /// the same file.
    pub fn outline(&self, rel: &str) -> Vec<OutlineEntry> {
        outline_of(self.symbols_in_file(rel))
    }
}

#[cfg(test)]
#[path = "symbol_picker_tests.rs"]
mod tests;

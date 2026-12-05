//! Name resolution by heuristics (ADR-0005): `#include` lines matched by
//! path suffix, and the candidates of "go to definition" ranked by context.
//! Nothing here knows C++ scoping: it picks the most plausible places and
//! says when it is not sure.

use crate::indexer::{Index, lock};
use crate::query::SymbolHit;
use crate::symbols::SymbolKind;
use std::collections::{HashMap, HashSet, VecDeque};

/// How deep the include graph of the current file is followed.
const MAX_INCLUDE_DEPTH: usize = 4;
/// Files visited at most, so a huge include graph stays fast.
const MAX_INCLUDED_FILES: usize = 800;

/// Where an identifier is used.
#[derive(Debug, Clone, Copy)]
pub struct DefinitionQuery<'a> {
    /// The file the cursor is in, relative to the project root.
    pub file: &'a str,
    /// The identifier under the cursor.
    pub name: &'a str,
    /// Scope written before it (`AFoo` for `AFoo::Bar`, `N::AFoo` for
    /// `N::AFoo::Bar`), without spaces; empty when there is none.
    pub qualifier: &'a str,
}

/// The places an identifier may be defined, best first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definitions {
    pub candidates: Vec<SymbolHit>,
    /// The first candidate clearly wins: jump to it without asking.
    pub decisive: bool,
}

/// Ranking of one candidate; later fields only break ties of earlier ones.
/// This is the order of the spec: qualified context, same file, files the
/// current file includes, project before engine, definitions before
/// declarations. A definition is ranked at least as high as its own
/// declaration, so a declaration leads to its body. One more rule comes before the ranking: a class and its
/// constructors share a name, and with no scope written the class is what the
/// name means, so the constructors are left out when the class is a candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    qualified: bool,
    same_file: bool,
    /// 2: included directly, 1: through other includes, 0: not included.
    included: u8,
    project: bool,
    definition: bool,
}

impl Rank {
    /// Everything but the declaration / definition tie-break.
    fn context(self) -> (bool, bool, u8, bool) {
        (self.qualified, self.same_file, self.included, self.project)
    }
}

/// `::` (C++) and `.` (C#) both separate scopes: compared as one.
fn canonical(scope: &str) -> String {
    scope.replace("::", ".")
}

/// Whether `container` (`N::AFoo`, `N.AFoo`) is the scope the user wrote
/// (`AFoo`, `N::AFoo`, `N.AFoo`).
fn container_matches(container: &str, qualifier: &str) -> bool {
    let (container, qualifier) = (canonical(container), canonical(qualifier));
    container == qualifier
        || container
            .strip_suffix(qualifier.as_str())
            .is_some_and(|rest| rest.ends_with('.'))
}

/// Whether `h` is a constructor or destructor: a method called like its class.
fn is_constructor(h: &SymbolHit) -> bool {
    h.symbol.kind == SymbolKind::Method
        && canonical(&h.symbol.container)
            .rsplit('.')
            .next()
            .is_some_and(|class| class == h.symbol.name.trim_start_matches('~'))
}

/// Whether `h` names a type (rather than a function or a value).
fn is_type(h: &SymbolHit) -> bool {
    matches!(
        h.symbol.kind,
        SymbolKind::Class
            | SymbolKind::Struct
            | SymbolKind::Union
            | SymbolKind::Enum
            | SymbolKind::Interface
    )
}

/// Orders `hits` for a use of `query.name` in `query.file`. `included` maps
/// the files the current file includes to 2 (directly) or 1 (indirectly).
pub fn rank_definitions(
    hits: Vec<SymbolHit>,
    query: &DefinitionQuery,
    included: &HashMap<String, u8>,
) -> Definitions {
    let qualifier = query.qualifier.trim_start_matches("::");
    let any_qualified = !qualifier.is_empty()
        && hits
            .iter()
            .any(|h| container_matches(&h.symbol.container, qualifier));
    // `AHero` alone means the class, not its constructors.
    let drop_constructors = qualifier.is_empty() && hits.iter().any(is_type);
    let mut ranked: Vec<(Rank, SymbolHit)> = hits
        .into_iter()
        .filter(|h| !any_qualified || container_matches(&h.symbol.container, qualifier))
        .filter(|h| !(drop_constructors && is_constructor(h)))
        .map(|h| {
            let rank = Rank {
                qualified: any_qualified,
                same_file: h.file == query.file,
                included: included.get(&h.file).copied().unwrap_or(0),
                project: !h.engine,
                definition: h.symbol.is_definition,
            };
            (rank, h)
        })
        .collect();
    // A definition is where its declaration leads: it takes the context of
    // its best declaration, so F12 on a method declared in the current
    // header jumps to its body in the .cpp rather than to the line itself.
    let lifted: Vec<(bool, bool, u8, bool)> = ranked
        .iter()
        .map(|(rank, h)| {
            if !h.symbol.is_definition {
                return rank.context();
            }
            ranked
                .iter()
                .filter(|(_, d)| {
                    !d.symbol.is_definition
                        && d.symbol.qualified_name == h.symbol.qualified_name
                        && d.symbol.kind == h.symbol.kind
                })
                .map(|(r, _)| r.context())
                .fold(rank.context(), std::cmp::max)
        })
        .collect();
    for ((rank, _), (qualified, same_file, included, project)) in ranked.iter_mut().zip(lifted) {
        *rank = Rank {
            qualified,
            same_file,
            included,
            project,
            definition: rank.definition,
        };
    }
    ranked.sort_by(|(ra, a), (rb, b)| {
        rb.cmp(ra)
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.symbol.line.cmp(&b.symbol.line))
    });
    let decisive = match ranked.first() {
        None => false,
        Some((top, first)) => {
            let group: Vec<&SymbolHit> = ranked
                .iter()
                .take_while(|(r, _)| r.context() == top.context())
                .map(|(_, h)| h)
                .collect();
            // Alone in its tier, or the declaration and the definition of
            // the same thing.
            group.len() == 1
                || (group.len() == 2
                    && group[0].symbol.is_definition != group[1].symbol.is_definition
                    && group[0].symbol.qualified_name == group[1].symbol.qualified_name
                    && group[0].symbol.kind == group[1].symbol.kind
                    && first.symbol.is_definition)
        }
    };
    Definitions {
        candidates: ranked.into_iter().map(|(_, h)| h).collect(),
        decisive,
    }
}

/// `include` as written in `from` (relative path of the including file),
/// made relative to the project when it starts with `./` or `../`. Always
/// `/` separated, no leading `./`.
pub fn normalize_include(from: &str, include: &str) -> String {
    let include = include.replace('\\', "/");
    if !(include.starts_with("./") || include.starts_with("../")) {
        return include;
    }
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop(); // the including file's own name
    for seg in include.split('/') {
        match seg {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// The module a file belongs to, as the path up to and including the folder
/// after `Source` (`Source/MyGame` for `Source/MyGame/Public/Foo.h`).
pub fn module_of(path: &str) -> Option<&str> {
    let mut start = 0;
    let mut after_source = false;
    for seg in path.split('/') {
        let end = start + seg.len();
        if after_source {
            return Some(&path[..end]);
        }
        after_source = seg.eq_ignore_ascii_case("Source");
        start = end + 1;
    }
    None
}

fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// `candidates` (relative paths of files that end like `include`), best
/// first for an include written in `from`: same folder, then same module,
/// then the shortest path.
pub fn rank_includes(from: &str, mut candidates: Vec<String>) -> Vec<String> {
    let from_module = module_of(from);
    let from_dir = folder_of(from);
    candidates.sort_by_cached_key(|c| {
        (
            std::cmp::Reverse(folder_of(c) == from_dir),
            std::cmp::Reverse(from_module.is_some() && module_of(c) == from_module),
            c.len(),
            c.clone(),
        )
    });
    candidates
}

/// Whether `path` is `include` or ends with `/include`, ignoring case.
fn ends_with_path(path: &str, include: &str) -> bool {
    let (p, i) = (path.to_lowercase(), include.to_lowercase());
    p == i || p.ends_with(&format!("/{i}"))
}

impl Index {
    /// The indexed files `#include "include"` may mean when written in
    /// `from`, best first. Matches by path suffix (no include paths are
    /// computed), so `A/B.h` finds `Source/X/A/B.h`.
    pub fn resolve_include_all(&self, from: &str, include: &str) -> Vec<String> {
        let include = normalize_include(from, include);
        let Some(basename) = include.rsplit('/').next().map(str::to_lowercase) else {
            return Vec::new();
        };
        let files = {
            let conn = lock(&self.inner.reader);
            let run = || -> rusqlite::Result<Vec<String>> {
                let mut stmt = conn.prepare_cached("SELECT path FROM files WHERE basename = ?1")?;
                let rows = stmt.query_map([&basename], |r| r.get(0))?;
                rows.collect()
            };
            run().unwrap_or_default()
        };
        let matching = files
            .into_iter()
            .filter(|p| ends_with_path(p, &include))
            .collect();
        rank_includes(from, matching)
    }

    /// The file `#include "include"` means in `from`, if the index has it.
    pub fn resolve_include(&self, from: &str, include: &str) -> Option<String> {
        self.resolve_include_all(from, include).into_iter().next()
    }

    /// Like [`Index::resolve_include`], falling back to the engine headers
    /// when the project has no such file. The flag tells which one it is.
    pub fn resolve_include_or_engine(&self, from: &str, include: &str) -> Option<(String, bool)> {
        if let Some(found) = self.resolve_include(from, include) {
            return Some((found, false));
        }
        let engine = self.engine()?;
        engine.resolve_include(from, include).map(|f| (f, true))
    }

    /// Files `from` includes: 2 for direct includes, 1 for those reached
    /// through other includes (bounded depth).
    pub fn included_files(&self, from: &str) -> HashMap<String, u8> {
        let mut found: HashMap<String, u8> = HashMap::new();
        let mut seen: HashSet<String> = HashSet::from([from.to_string()]);
        let mut queue: VecDeque<(String, usize)> = VecDeque::from([(from.to_string(), 0)]);
        while let Some((file, depth)) = queue.pop_front() {
            if depth >= MAX_INCLUDE_DEPTH || found.len() >= MAX_INCLUDED_FILES {
                continue;
            }
            for inc in self.includes_of_file(&file) {
                let Some((target, engine)) = self.resolve_include_or_engine(&file, &inc.path)
                else {
                    continue;
                };
                let level = if depth == 0 { 2 } else { 1 };
                let entry = found.entry(target.clone()).or_insert(level);
                *entry = (*entry).max(level);
                // The engine's own includes are not followed: they would
                // fill the budget with files nobody asked about.
                if !engine && seen.insert(target.clone()) {
                    queue.push_back((target, depth + 1));
                }
            }
        }
        found
    }

    /// Where the identifier of `query` may be defined, best first.
    pub fn definitions(&self, query: &DefinitionQuery) -> Definitions {
        let hits = self.symbols_named(query.name);
        // The include graph is only worth walking when there is a choice.
        let included = if hits.len() > 1 {
            self.included_files(query.file)
        } else {
            HashMap::new()
        };
        rank_definitions(hits, query, &included)
    }
}

#[cfg(test)]
#[path = "resolve_tests.rs"]
mod tests;

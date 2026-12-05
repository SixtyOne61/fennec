//! Deduplicated problem list backing the Problems panel.

use crate::{Diagnostic, ProblemSource, Severity};
use regex::Regex;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;

/// A deduplicated problem: one row in the Problems panel.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Problem {
    pub id: u64,
    pub source: ProblemSource,
    pub diagnostic: Diagnostic,
    pub count: u32,
    /// Milliseconds since the Unix epoch.
    pub first_seen: u64,
    pub last_seen: u64,
}

/// What [`ProblemStore::add`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddOutcome {
    pub id: u64,
    /// `false` when the problem was a repeat and only its count changed.
    pub is_new: bool,
}

/// Strips what changes between repeats of the same problem: numbers, hex
/// addresses and object instance suffixes (`BP_Enemy_C_12`).
pub fn normalize_message(message: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re =
        RE.get_or_init(|| Regex::new(r"0x[0-9A-Fa-f]+|\d+(?:\.\d+)?").expect("normalize regex"));
    re.replace_all(message.trim(), "#").into_owned()
}

type Key = (ProblemSource, Severity, Option<String>, String);

fn key(source: ProblemSource, d: &Diagnostic) -> Key {
    // Compiler problems with a location are distinct per location; runtime log
    // problems are grouped by category and normalized text.
    let text = match &d.location {
        Some(loc) if source == ProblemSource::Build => {
            format!("{}:{}:{}", loc.file.display(), loc.line, d.message)
        }
        _ => normalize_message(&d.message),
    };
    (source, d.severity, d.category.clone(), text)
}

#[derive(Debug, Default)]
pub struct ProblemStore {
    items: Vec<Problem>,
    index: HashMap<Key, usize>,
    next_id: u64,
}

impl ProblemStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(
        &mut self,
        source: ProblemSource,
        diagnostic: Diagnostic,
        now_ms: u64,
    ) -> AddOutcome {
        let k = key(source, &diagnostic);
        if let Some(&i) = self.index.get(&k) {
            let p = &mut self.items[i];
            p.count = p.count.saturating_add(1);
            p.last_seen = now_ms;
            return AddOutcome {
                id: p.id,
                is_new: false,
            };
        }
        self.next_id += 1;
        let id = self.next_id;
        self.index.insert(k, self.items.len());
        self.items.push(Problem {
            id,
            source,
            diagnostic,
            count: 1,
            first_seen: now_ms,
            last_seen: now_ms,
        });
        AddOutcome { id, is_new: true }
    }

    /// Appends a detail line (call stack, note) to a problem's first occurrence.
    pub fn add_detail(&mut self, id: u64, line: String) {
        if let Some(p) = self.items.iter_mut().find(|p| p.id == id && p.count == 1) {
            p.diagnostic.details.push(line);
        }
    }

    pub fn get(&self, id: u64) -> Option<&Problem> {
        self.items.iter().find(|p| p.id == id)
    }

    pub fn clear_source(&mut self, source: ProblemSource) {
        self.items.retain(|p| p.source != source);
        self.reindex();
    }

    pub fn all(&self) -> &[Problem] {
        &self.items
    }

    /// Number of problems (deduplicated) at each severity.
    pub fn counts(&self) -> HashMap<Severity, usize> {
        let mut m = HashMap::new();
        for p in &self.items {
            *m.entry(p.diagnostic.severity).or_default() += 1;
        }
        m
    }

    fn reindex(&mut self) {
        self.index = self
            .items
            .iter()
            .enumerate()
            .map(|(i, p)| (key(p.source, &p.diagnostic), i))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Location;

    fn err(msg: &str) -> Diagnostic {
        let mut d = Diagnostic::new(Severity::Error, msg);
        d.category = Some("LogTemp".into());
        d
    }

    #[test]
    fn repeated_runtime_errors_are_grouped() {
        let mut s = ProblemStore::new();
        let a = s.add(ProblemSource::Editor, err("Enemy 12 has 0x00FF health"), 1);
        let b = s.add(ProblemSource::Editor, err("Enemy 7 has 0x0A00 health"), 5);
        assert!(a.is_new);
        assert!(!b.is_new);
        assert_eq!(a.id, b.id);
        let p = s.get(a.id).unwrap();
        assert_eq!((p.count, p.first_seen, p.last_seen), (2, 1, 5));
        assert_eq!(s.all().len(), 1);
    }

    #[test]
    fn different_category_or_severity_is_not_grouped() {
        let mut s = ProblemStore::new();
        s.add(ProblemSource::Editor, err("boom"), 0);
        let mut w = err("boom");
        w.severity = Severity::Warning;
        s.add(ProblemSource::Editor, w, 0);
        let mut other = err("boom");
        other.category = Some("LogAI".into());
        s.add(ProblemSource::Editor, other, 0);
        assert_eq!(s.all().len(), 3);
    }

    #[test]
    fn build_problems_are_distinct_per_location() {
        let mut s = ProblemStore::new();
        for line in [3, 4] {
            let mut d = Diagnostic::new(Severity::Error, "undeclared identifier");
            d.location = Some(Location {
                file: "a.cpp".into(),
                line,
                column: None,
            });
            s.add(ProblemSource::Build, d, 0);
        }
        assert_eq!(s.all().len(), 2);
    }

    #[test]
    fn clearing_a_source_keeps_others_and_reindexes() {
        let mut s = ProblemStore::new();
        s.add(ProblemSource::Build, err("b"), 0);
        let e = s.add(ProblemSource::Editor, err("e"), 0);
        s.clear_source(ProblemSource::Build);
        assert_eq!(s.all().len(), 1);
        let again = s.add(ProblemSource::Editor, err("e"), 1);
        assert_eq!(again.id, e.id);
        assert_eq!(s.counts().get(&Severity::Error), Some(&1));
    }

    #[test]
    fn details_attach_only_to_first_occurrence() {
        let mut s = ProblemStore::new();
        let a = s.add(ProblemSource::Editor, err("ensure"), 0);
        s.add_detail(a.id, "[Callstack] a".into());
        s.add(ProblemSource::Editor, err("ensure"), 1);
        s.add_detail(a.id, "[Callstack] a".into());
        assert_eq!(s.get(a.id).unwrap().diagnostic.details.len(), 1);
    }
}

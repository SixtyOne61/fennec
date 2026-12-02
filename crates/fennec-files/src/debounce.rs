//! Coalescing of raw file-system events into debounced batches.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// What happened to a path between two batches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    /// Did not exist at the previous batch, exists now (as far as events tell).
    Created,
    /// Existed before and still does; its content or children may differ.
    Modified,
    /// Existed before, gone now.
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Absolute path.
    pub path: PathBuf,
    pub kind: ChangeKind,
}

/// What the watcher reports to subscribers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchEvent {
    /// Changes in sorted path order, events in excluded folders left out.
    Changes(Vec<Change>),
    /// Events were lost (buffer overflow, too many changes, ignore files
    /// edited, exclusion settings changed): anything cached must be re-read.
    Rescan,
}

/// Pure debounce state; the watcher thread feeds it and asks when to flush.
#[derive(Debug)]
pub(crate) struct Debouncer {
    quiet: Duration,
    max_wait: Duration,
    max_paths: usize,
    /// `None`: events cancelled out (created then removed).
    pending: BTreeMap<PathBuf, Option<ChangeKind>>,
    rescan: bool,
    first: Option<Instant>,
    last: Option<Instant>,
}

/// State of a path after `new` happened on top of `prev`.
fn coalesce(prev: Option<ChangeKind>, new: ChangeKind) -> Option<ChangeKind> {
    use ChangeKind::*;
    match (prev, new) {
        (None, k) => Some(k),
        (Some(Created), Removed) => None,
        (Some(Created), _) => Some(Created),
        (Some(Modified), Removed) => Some(Removed),
        (Some(Modified), _) => Some(Modified),
        (Some(Removed), Removed) => Some(Removed),
        (Some(Removed), _) => Some(Modified),
    }
}

impl Debouncer {
    /// `quiet`: flush once no event came for this long. `max_wait`: flush
    /// anyway this long after the first pending event. `max_paths`: beyond
    /// this many pending paths the batch becomes a rescan (bounded memory).
    pub(crate) fn new(quiet: Duration, max_wait: Duration, max_paths: usize) -> Self {
        Self {
            quiet,
            max_wait,
            max_paths,
            pending: BTreeMap::new(),
            rescan: false,
            first: None,
            last: None,
        }
    }

    fn touch(&mut self, now: Instant) {
        self.first.get_or_insert(now);
        self.last = Some(now);
    }

    pub(crate) fn push(&mut self, path: PathBuf, kind: ChangeKind, now: Instant) {
        self.touch(now);
        if self.rescan {
            return;
        }
        // A path seen before in this batch whose events cancelled out was
        // created inside the batch: it starts again from "created".
        let state = match self.pending.get(&path) {
            None => coalesce(None, kind),
            Some(None) => match kind {
                ChangeKind::Removed => None,
                _ => Some(ChangeKind::Created),
            },
            Some(Some(prev)) => coalesce(Some(*prev), kind),
        };
        self.pending.insert(path, state);
        if self.pending.len() > self.max_paths {
            self.push_rescan(now);
        }
    }

    pub(crate) fn push_rescan(&mut self, now: Instant) {
        self.touch(now);
        self.rescan = true;
        self.pending = BTreeMap::new();
    }

    /// When the pending batch is due, if any.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        let (first, last) = (self.first?, self.last?);
        Some((last + self.quiet).min(first + self.max_wait))
    }

    /// The pending batch if it is due at `now`. A batch whose events all
    /// cancelled out yields nothing.
    pub(crate) fn take_due(&mut self, now: Instant) -> Option<WatchEvent> {
        if self.deadline()? > now {
            return None;
        }
        self.first = None;
        self.last = None;
        if std::mem::take(&mut self.rescan) {
            return Some(WatchEvent::Rescan);
        }
        let changes: Vec<Change> = std::mem::take(&mut self.pending)
            .into_iter()
            .filter_map(|(path, kind)| Some(Change { path, kind: kind? }))
            .collect();
        (!changes.is_empty()).then_some(WatchEvent::Changes(changes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ChangeKind::*;

    const Q: Duration = Duration::from_millis(200);
    const MAX: Duration = Duration::from_millis(1000);

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn changes(e: Option<WatchEvent>) -> Vec<(String, ChangeKind)> {
        match e {
            Some(WatchEvent::Changes(c)) => c
                .into_iter()
                .map(|c| (c.path.to_string_lossy().into_owned(), c.kind))
                .collect(),
            other => panic!("expected changes, got {other:?}"),
        }
    }

    #[test]
    fn nothing_pending_means_no_deadline() {
        let mut d = Debouncer::new(Q, MAX, 100);
        let t0 = Instant::now();
        assert_eq!(d.deadline(), None);
        assert_eq!(d.take_due(ms(t0, 5000)), None);
    }

    #[test]
    fn flushes_after_a_quiet_period() {
        let mut d = Debouncer::new(Q, MAX, 100);
        let t0 = Instant::now();
        d.push("b".into(), Modified, t0);
        d.push("a".into(), Created, ms(t0, 100));
        assert_eq!(d.deadline(), Some(ms(t0, 300)));
        assert_eq!(d.take_due(ms(t0, 299)), None);
        assert_eq!(
            changes(d.take_due(ms(t0, 300))),
            vec![("a".into(), Created), ("b".into(), Modified)]
        );
        assert_eq!(d.deadline(), None);
    }

    #[test]
    fn constant_churn_still_flushes_at_max_wait() {
        let mut d = Debouncer::new(Q, MAX, 100);
        let t0 = Instant::now();
        for i in 0..=10 {
            d.push(format!("f{i}").into(), Modified, ms(t0, i * 100));
        }
        assert_eq!(d.deadline(), Some(ms(t0, 1000)));
        assert_eq!(changes(d.take_due(ms(t0, 1000))).len(), 11);
    }

    #[test]
    fn events_on_one_path_coalesce() {
        let t0 = Instant::now();
        let run = |kinds: &[ChangeKind]| {
            let mut d = Debouncer::new(Q, MAX, 100);
            for k in kinds {
                d.push("p".into(), *k, t0);
            }
            d.take_due(ms(t0, 1000))
        };
        let one = |k| {
            Some(WatchEvent::Changes(vec![Change {
                path: "p".into(),
                kind: k,
            }]))
        };
        assert_eq!(run(&[Created, Modified]), one(Created));
        assert_eq!(run(&[Modified, Modified]), one(Modified));
        assert_eq!(run(&[Modified, Removed]), one(Removed));
        // Deleted then written again (safe save): it existed before and after.
        assert_eq!(run(&[Removed, Created]), one(Modified));
        assert_eq!(run(&[Removed, Created, Removed]), one(Removed));
        // A temporary file nobody saw.
        assert_eq!(run(&[Created, Modified, Removed]), None);
    }

    #[test]
    fn too_many_paths_become_a_rescan() {
        let mut d = Debouncer::new(Q, MAX, 3);
        let t0 = Instant::now();
        for i in 0..4 {
            d.push(format!("f{i}").into(), Created, t0);
        }
        d.push("later".into(), Created, ms(t0, 10));
        assert_eq!(d.take_due(ms(t0, 500)), Some(WatchEvent::Rescan));
        assert_eq!(d.deadline(), None);
    }

    #[test]
    fn rescan_wins_over_pending_changes() {
        let mut d = Debouncer::new(Q, MAX, 100);
        let t0 = Instant::now();
        d.push("a".into(), Created, t0);
        d.push_rescan(ms(t0, 50));
        d.push("b".into(), Created, ms(t0, 60));
        assert_eq!(d.deadline(), Some(ms(t0, 260)));
        assert_eq!(d.take_due(ms(t0, 260)), Some(WatchEvent::Rescan));
        d.push("c".into(), Removed, ms(t0, 300));
        assert_eq!(
            changes(d.take_due(ms(t0, 500))),
            vec![("c".into(), Removed)]
        );
    }
}

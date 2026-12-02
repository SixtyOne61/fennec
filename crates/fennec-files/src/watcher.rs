//! One recursive `notify` watcher per project, feeding a debounce thread.

use crate::debounce::{ChangeKind, Debouncer, WatchEvent};
use notify::event::{EventKind, ModifyKind, RenameMode};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::time::{Duration, Instant};

/// Debounce: flush after this long without events...
const QUIET: Duration = Duration::from_millis(200);
/// ...or this long after the first one, under constant churn.
const MAX_WAIT: Duration = Duration::from_millis(1000);
/// Pending distinct paths before a batch turns into a rescan.
const MAX_PATHS: usize = 10_000;
/// Raw events queued between notify and the debounce thread. When full,
/// events are dropped and a rescan is reported (fixed memory).
const QUEUE: usize = 8_192;

/// A raw event, reduced to what the debouncer needs.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Raw {
    Rescan,
    Paths(Vec<(PathBuf, ChangeKind)>),
}

pub(crate) fn classify(event: &Event) -> Raw {
    use ChangeKind::*;
    if event.need_rescan() {
        return Raw::Rescan;
    }
    let all = |k: ChangeKind| event.paths.iter().map(|p| (p.clone(), k)).collect();
    Raw::Paths(match event.kind {
        EventKind::Access(_) => Vec::new(),
        EventKind::Create(_) => all(Created),
        EventKind::Remove(_) => all(Removed),
        EventKind::Modify(ModifyKind::Name(RenameMode::From)) => all(Removed),
        EventKind::Modify(ModifyKind::Name(RenameMode::To)) => all(Created),
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => match event.paths.as_slice() {
            [from, to] => vec![(from.clone(), Removed), (to.clone(), Created)],
            _ => all(Modified),
        },
        // Unknown direction or plain changes: consumers check the disk.
        _ => all(Modified),
    })
}

enum Msg {
    Change(PathBuf, ChangeKind),
    Rescan,
    Wake,
}

/// Running watcher; dropping it stops the watch and its thread.
pub(crate) struct Watcher {
    _inner: RecommendedWatcher,
    stop: Arc<AtomicBool>,
    wake: SyncSender<Msg>,
}

impl Watcher {
    /// Watches `root` recursively. `keep` runs on notify's thread for each
    /// path and drops events early (excluded folders); `deliver` runs on the
    /// debounce thread with each batch.
    pub(crate) fn start(
        root: &Path,
        keep: impl Fn(&Path) -> bool + Send + 'static,
        deliver: impl FnMut(WatchEvent) + Send + 'static,
    ) -> notify::Result<Self> {
        let (tx, rx) = sync_channel(QUEUE);
        let overflow = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));

        let send = {
            let tx = tx.clone();
            let overflow = overflow.clone();
            move |m: Msg| {
                if let Err(TrySendError::Full(_)) = tx.try_send(m) {
                    overflow.store(true, Ordering::Relaxed);
                }
            }
        };
        let mut inner = notify::recommended_watcher(move |res: notify::Result<Event>| match res {
            Ok(event) => match classify(&event) {
                Raw::Rescan => send(Msg::Rescan),
                Raw::Paths(paths) => {
                    for (p, k) in paths {
                        if keep(&p) {
                            send(Msg::Change(p, k));
                        }
                    }
                }
            },
            Err(e) => log::warn!("file watcher: {e}"),
        })?;
        inner.watch(root, RecursiveMode::Recursive)?;

        let thread_stop = stop.clone();
        std::thread::Builder::new()
            .name("fennec-files-watch".into())
            .spawn(move || run(rx, overflow, thread_stop, deliver))
            .map_err(notify::Error::io)?;
        Ok(Self {
            _inner: inner,
            stop,
            wake: tx,
        })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.wake.try_send(Msg::Wake);
    }
}

fn run(
    rx: Receiver<Msg>,
    overflow: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    mut deliver: impl FnMut(WatchEvent),
) {
    let mut debouncer = Debouncer::new(QUIET, MAX_WAIT, MAX_PATHS);
    loop {
        let timeout = debouncer.deadline().map_or(Duration::from_secs(3600), |d| {
            d.saturating_duration_since(Instant::now())
        });
        let msg = rx.recv_timeout(timeout);
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let now = Instant::now();
        match msg {
            Ok(Msg::Change(p, k)) => debouncer.push(p, k, now),
            Ok(Msg::Rescan) => debouncer.push_rescan(now),
            Ok(Msg::Wake) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if overflow.swap(false, Ordering::Relaxed) {
            debouncer.push_rescan(now);
        }
        if let Some(event) = debouncer.take_due(Instant::now()) {
            deliver(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ChangeKind::*;
    use notify::event::{CreateKind, DataChange, Flag, RemoveKind};

    fn ev(kind: EventKind, paths: &[&str]) -> Event {
        paths
            .iter()
            .fold(Event::new(kind), |e, p| e.add_path(PathBuf::from(p)))
    }

    fn paths(v: &[(&str, ChangeKind)]) -> Raw {
        Raw::Paths(v.iter().map(|(p, k)| (PathBuf::from(p), *k)).collect())
    }

    #[test]
    fn notify_events_map_to_changes() {
        assert_eq!(
            classify(&ev(EventKind::Create(CreateKind::Any), &["a"])),
            paths(&[("a", Created)])
        );
        assert_eq!(
            classify(&ev(EventKind::Remove(RemoveKind::Any), &["a"])),
            paths(&[("a", Removed)])
        );
        assert_eq!(
            classify(&ev(
                EventKind::Modify(ModifyKind::Data(DataChange::Any)),
                &["a"]
            )),
            paths(&[("a", Modified)])
        );
        // Windows reports renames as two events.
        assert_eq!(
            classify(&ev(
                EventKind::Modify(ModifyKind::Name(RenameMode::From)),
                &["old"]
            )),
            paths(&[("old", Removed)])
        );
        assert_eq!(
            classify(&ev(
                EventKind::Modify(ModifyKind::Name(RenameMode::To)),
                &["new"]
            )),
            paths(&[("new", Created)])
        );
        assert_eq!(
            classify(&ev(
                EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
                &["old", "new"]
            )),
            paths(&[("old", Removed), ("new", Created)])
        );
        assert_eq!(
            classify(&ev(
                EventKind::Access(notify::event::AccessKind::Any),
                &["a"]
            )),
            paths(&[])
        );
    }

    #[test]
    fn overflow_is_a_rescan() {
        let e = Event::new(EventKind::Other).set_flag(Flag::Rescan);
        assert_eq!(classify(&e), Raw::Rescan);
    }
}

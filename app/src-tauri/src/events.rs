//! Events pushed to a window, batched every ~50 ms over a Tauri channel so a
//! build printing thousands of lines per second does not flood the IPC.

use fennec_diagnostics::{Problem, ProblemSource, Severity};
use fennec_files::{FileMatches, SearchSummary};
use fennec_index::IndexStatus;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::ipc::Channel;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Pane {
    Build,
    Run,
    Editor,
    /// Output of a debug session (module `debug`).
    Debug,
}

impl Pane {
    pub const ALL: [Self; 4] = [Self::Build, Self::Run, Self::Editor, Self::Debug];
}

/// One console line. Short field names: there can be a lot of them.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Line {
    /// Text.
    pub t: String,
    /// Level: `v` verbose, `l` log, `d` display, `w` warning, `e` error, `f` fatal/crash,
    /// `c` command echo, `i` Fennec info.
    #[cfg_attr(test, ts(type = r#""v" | "l" | "d" | "w" | "e" | "f" | "c" | "i""#))]
    pub l: char,
    /// Unreal log category.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub c: Option<String>,
    /// Problem id, when the line produced or repeated a problem.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub p: Option<u64>,
}

/// Longest console line kept, in bytes. A runaway line (a dump, a minified
/// blob) would otherwise sit in the webview's memory for the whole session.
const MAX_LINE_BYTES: usize = 4096;

/// Cuts `text` to `MAX_LINE_BYTES` on a char boundary, marking the cut.
fn cap_line(mut text: String) -> String {
    if text.len() > MAX_LINE_BYTES {
        let mut end = MAX_LINE_BYTES;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push('…');
    }
    text
}

impl Line {
    pub fn new(t: impl Into<String>, l: char) -> Self {
        Self {
            t: cap_line(t.into()),
            l,
            c: None,
            p: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum UiEvent {
    Lines {
        pane: Pane,
        lines: Vec<Line>,
    },
    ClearPane {
        pane: Pane,
    },
    Problem {
        problem: Problem,
    },
    ProblemsCleared {
        source: ProblemSource,
    },
    #[serde(rename_all = "camelCase")]
    Process {
        pane: Pane,
        running: bool,
        code: Option<i32>,
        killed: bool,
        label: String,
    },
    #[serde(rename_all = "camelCase")]
    EditorSession {
        running: bool,
        external: bool,
        connected: bool,
        /// Why editor discovery is unavailable (e.g. UDP port in use).
        discovery_error: Option<String>,
    },
    /// A Live Coding compile started or ended in the editor.
    LiveCoding {
        compiling: bool,
    },
    /// A new problem worth an alert (toast / OS notification).
    #[serde(rename_all = "camelCase")]
    Alert {
        severity: Severity,
        problem_id: Option<u64>,
        message: String,
        first_in_session: bool,
    },
    /// Files of the open project changed on disk (see `Session::watch_files`).
    /// `rescan`: events were lost or exclusions changed, anything cached
    /// (tree listings...) must be read again; `changes` is then empty.
    FilesChanged {
        changes: Vec<FileChange>,
        rescan: bool,
    },
    /// Files with matches of text search `id` (see `search::start`).
    SearchResults {
        id: u64,
        files: Vec<FileMatches>,
    },
    /// Text search `id` ended (finished, cancelled or at the match limit).
    SearchDone {
        id: u64,
        summary: SearchSummary,
    },
    /// Progress of the symbol index; `None` when the `index` module is off
    /// or no project is open.
    IndexStatus {
        status: Option<IndexStatus>,
    },
    /// Progress of the semantic search vectors; `None` when they are off
    /// or no project is open.
    SemanticStatus {
        status: Option<fennec_ai::SemanticStatus>,
    },
    /// The debug session changed phase (module `debug`). `attached`: Stop
    /// detaches instead of killing.
    DebugState {
        phase: crate::session::DebugPhase,
        attached: bool,
    },
    /// The debuggee stopped: `reason` is `breakpoint`, `step`, `pause` or
    /// `exception` (with a `description`: `Debug break`, `Access violation
    /// (0xC0000005)`...). Sent once the stack is read: `location` is the
    /// first frame with a source file on this machine, if any; `stack` the
    /// first page of the call stack. `stop` counts the stops of the window
    /// (`debug_stack` asks for more frames of this one).
    #[serde(rename_all = "camelCase")]
    DebugStopped {
        stop: u64,
        thread_id: i64,
        reason: String,
        description: Option<String>,
        text: Option<String>,
        location: Option<crate::session::DebugLocation>,
        stack: Option<crate::session::DebugStack>,
    },
    /// The breakpoints of a file changed (set, bound, unbound).
    DebugBreakpoints {
        file: crate::session::DebugFileBreakpoints,
    },
    /// The debug session ended: the debuggee's exit code when it exited,
    /// `detached` for an attached process, `error` when the session failed
    /// (the debug host died or did not start).
    #[serde(rename_all = "camelCase")]
    DebugEnded {
        exit_code: Option<i64>,
        detached: bool,
        error: Option<String>,
        /// The error is a denied attach (an elevated process, another
        /// user's): Fennec must run as administrator.
        access_denied: bool,
    },
    /// Debug is launching an editor whose engine has no PDB files: shown
    /// once per project; `engine` names the engine build for "Don't show
    /// again for this engine".
    DebugSymbolsMissing {
        engine: String,
        kind: crate::session::DebugEngineKind,
    },
    /// Something the user should know or act on (`key` is an i18n key).
    Notice {
        key: String,
        detail: Option<String>,
        action: Option<String>,
    },
}

/// One changed path, relative to the project root with `/` separators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct FileChange {
    pub path: String,
    /// `created`, `modified` or `removed`.
    #[cfg_attr(test, ts(type = r#""created" | "modified" | "removed""#))]
    pub kind: &'static str,
}

const FLUSH_EVERY: Duration = Duration::from_millis(50);
const MAX_BUFFERED: usize = 200_000;

/// Sends events to one window. Cheap to clone.
#[derive(Clone)]
pub struct EventBus {
    tx: Sender<UiEvent>,
    channel: Arc<Mutex<Option<Channel<Vec<UiEvent>>>>>,
    /// Build/run lines kept for the MCP `build_output` tool (ADR-0010).
    pub output: crate::mcp::OutputTap,
}

impl EventBus {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let channel: Arc<Mutex<Option<Channel<Vec<UiEvent>>>>> = Arc::default();
        let ch = channel.clone();
        let _ = std::thread::Builder::new()
            .name("fennec-events".into())
            .spawn(move || pump(rx, ch));
        Self {
            tx,
            channel,
            output: Default::default(),
        }
    }

    pub fn subscribe(&self, channel: Channel<Vec<UiEvent>>) {
        *self.channel.lock().expect("channel") = Some(channel);
    }

    /// The window's channel, once subscribed: what a session that replaces
    /// this one takes over (the window subscribes only once, at startup).
    pub fn channel(&self) -> Option<Channel<Vec<UiEvent>>> {
        self.channel.lock().expect("channel").clone()
    }

    pub fn send(&self, e: UiEvent) {
        self.output.observe(&e);
        let _ = self.tx.send(e);
    }

    pub fn lines(&self, pane: Pane, lines: Vec<Line>) {
        if !lines.is_empty() {
            self.send(UiEvent::Lines { pane, lines });
        }
    }

    pub fn info(&self, pane: Pane, text: impl Into<String>) {
        self.lines(pane, vec![Line::new(text, 'i')]);
    }

    pub fn notice(&self, key: &str, detail: Option<String>, action: Option<&str>) {
        self.send(UiEvent::Notice {
            key: key.into(),
            detail,
            action: action.map(Into::into),
        });
    }
}

/// Merges a batch: consecutive line events of a pane are joined and each
/// problem is sent once with its latest state.
fn coalesce(batch: Vec<UiEvent>) -> Vec<UiEvent> {
    let mut out: Vec<UiEvent> = Vec::with_capacity(batch.len());
    let mut problem_slot: HashMap<u64, usize> = HashMap::new();
    for e in batch {
        match e {
            UiEvent::Lines { pane, lines } => {
                if let Some(UiEvent::Lines {
                    pane: last,
                    lines: acc,
                }) = out.last_mut()
                    && *last == pane
                {
                    acc.extend(lines);
                    continue;
                }
                out.push(UiEvent::Lines { pane, lines });
            }
            UiEvent::Problem { problem } => {
                if let Some(&i) = problem_slot.get(&problem.id) {
                    out[i] = UiEvent::Problem { problem };
                } else {
                    problem_slot.insert(problem.id, out.len());
                    out.push(UiEvent::Problem { problem });
                }
            }
            UiEvent::SearchResults { id, files } => {
                if let Some(UiEvent::SearchResults {
                    id: last,
                    files: acc,
                }) = out.last_mut()
                    && *last == id
                {
                    acc.extend(files);
                    continue;
                }
                out.push(UiEvent::SearchResults { id, files });
            }
            // Only the latest progress matters.
            UiEvent::IndexStatus { status } => {
                // In place: `problem_slot` holds positions in `out`.
                match out
                    .iter()
                    .position(|e| matches!(e, UiEvent::IndexStatus { .. }))
                {
                    Some(i) => out[i] = UiEvent::IndexStatus { status },
                    None => out.push(UiEvent::IndexStatus { status }),
                }
            }
            UiEvent::SemanticStatus { status } => {
                match out
                    .iter()
                    .position(|e| matches!(e, UiEvent::SemanticStatus { .. }))
                {
                    Some(i) => out[i] = UiEvent::SemanticStatus { status },
                    None => out.push(UiEvent::SemanticStatus { status }),
                }
            }
            UiEvent::ProblemsCleared { .. } => {
                problem_slot.clear();
                out.push(e);
            }
            other => out.push(other),
        }
    }
    out
}

fn pump(rx: Receiver<UiEvent>, channel: Arc<Mutex<Option<Channel<Vec<UiEvent>>>>>) {
    pump_with(rx, |pending| {
        let guard = channel.lock().expect("channel");
        let Some(ch) = guard.as_ref() else {
            return false;
        };
        let batch = coalesce(std::mem::take(pending));
        // A closed window drops the channel; events are simply lost.
        let _ = ch.send(batch);
        true
    });
}

/// Collects events and hands them to `flush` at most every `FLUSH_EVERY`.
/// Blocks while nothing is pending (no timer when idle); only while events
/// wait does it sleep until the next flush is due. `flush` returns false when
/// it could not deliver (no window yet): the events stay pending and it is
/// tried again after `FLUSH_EVERY`. Returns when every sender is gone.
fn pump_with(rx: Receiver<UiEvent>, mut flush: impl FnMut(&mut Vec<UiEvent>) -> bool) {
    let mut pending: Vec<UiEvent> = Vec::new();
    let mut last_flush = Instant::now();
    loop {
        let received = if pending.is_empty() {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            let due = (last_flush + FLUSH_EVERY).saturating_duration_since(Instant::now());
            rx.recv_timeout(due)
        };
        match received {
            Ok(e) => {
                if pending.len() < MAX_BUFFERED {
                    pending.push(e);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if pending.is_empty() || last_flush.elapsed() < FLUSH_EVERY {
            continue;
        }
        // Also set when nothing could be delivered, so a missing window is
        // retried every `FLUSH_EVERY` instead of in a busy loop.
        flush(&mut pending);
        last_flush = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fennec_diagnostics::Diagnostic;

    fn notice(key: &str) -> UiEvent {
        UiEvent::Notice {
            key: key.into(),
            detail: None,
            action: None,
        }
    }

    /// Runs a pump on a thread; every flush appends its batch size to the log.
    fn spawn_pump(
        rx: Receiver<UiEvent>,
        deliver: bool,
    ) -> (Arc<Mutex<Vec<usize>>>, std::thread::JoinHandle<()>) {
        let log: Arc<Mutex<Vec<usize>>> = Arc::default();
        let l = log.clone();
        let handle = std::thread::spawn(move || {
            pump_with(rx, |pending| {
                l.lock().unwrap().push(pending.len());
                if deliver {
                    pending.clear();
                }
                deliver
            })
        });
        (log, handle)
    }

    #[test]
    fn a_new_bus_given_the_old_channel_reaches_the_window() {
        // A closed project's session goes, the window's channel stays.
        let (tx, rx) = mpsc::channel();
        let old = EventBus::new();
        old.subscribe(Channel::new(move |_| {
            let _ = tx.send(());
            Ok(())
        }));
        let new = EventBus::new();
        new.subscribe(old.channel().expect("subscribed"));
        new.send(notice("n"));
        assert!(rx.recv_timeout(Duration::from_secs(2)).is_ok());
    }

    #[test]
    fn the_pump_does_not_flush_or_tick_while_idle() {
        let (tx, rx) = mpsc::channel();
        let (log, handle) = spawn_pump(rx, true);
        std::thread::sleep(FLUSH_EVERY * 4);
        assert!(log.lock().unwrap().is_empty());
        // Blocked in recv(), it wakes up on disconnect and returns.
        drop(tx);
        handle.join().unwrap();
        assert!(log.lock().unwrap().is_empty());
    }

    #[test]
    fn the_pump_batches_events_arriving_within_a_window() {
        let (tx, rx) = mpsc::channel();
        let (log, handle) = spawn_pump(rx, true);
        // The first event after an idle time goes out at once...
        std::thread::sleep(FLUSH_EVERY * 2);
        tx.send(notice("a")).unwrap();
        std::thread::sleep(FLUSH_EVERY / 5);
        // ...the next ones wait for the window and leave together.
        for k in ["b", "c", "d"] {
            tx.send(notice(k)).unwrap();
        }
        std::thread::sleep(FLUSH_EVERY * 3);
        assert_eq!(*log.lock().unwrap(), vec![1, 3]);
        drop(tx);
        handle.join().unwrap();
    }

    #[test]
    fn events_wait_for_a_window_without_a_busy_loop() {
        let (tx, rx) = mpsc::channel();
        let (log, handle) = spawn_pump(rx, false);
        tx.send(notice("a")).unwrap();
        std::thread::sleep(FLUSH_EVERY * 5 + FLUSH_EVERY / 2);
        // Retried about every FLUSH_EVERY, nowhere near thousands of times.
        let tries = log.lock().unwrap().len();
        assert!((2..=7).contains(&tries), "{tries} tries");
        drop(tx);
        handle.join().unwrap();
    }

    #[test]
    fn long_lines_are_cut_on_a_char_boundary() {
        let long = "é".repeat(MAX_LINE_BYTES);
        let line = Line::new(long, 'l');
        assert!(line.t.len() <= MAX_LINE_BYTES + '…'.len_utf8());
        assert!(line.t.ends_with('…'));
        assert_eq!(Line::new("short", 'l').t, "short");
    }

    fn problem(id: u64, count: u32) -> Problem {
        Problem {
            id,
            source: ProblemSource::Build,
            diagnostic: Diagnostic::new(Severity::Error, "x"),
            count,
            first_seen: 0,
            last_seen: 0,
        }
    }

    fn status(done: usize) -> Option<fennec_index::IndexStatus> {
        Some(fennec_index::IndexStatus {
            state: fennec_index::IndexState::Indexing,
            done,
            total: 10,
            files: 0,
            symbols: 0,
            engine: None,
        })
    }

    #[test]
    fn only_the_latest_index_status_is_kept_and_in_place() {
        let batch = vec![
            UiEvent::IndexStatus { status: status(1) },
            UiEvent::Problem {
                problem: problem(1, 1),
            },
            UiEvent::IndexStatus { status: status(5) },
            UiEvent::Problem {
                problem: problem(1, 2),
            },
            UiEvent::IndexStatus { status: None },
        ];
        let out = coalesce(batch);
        // The status stays where the first one was, so the positions the
        // problem updates remember are still right.
        assert_eq!(out.len(), 2, "{out:?}");
        assert!(matches!(&out[0], UiEvent::IndexStatus { status: None }));
        assert!(matches!(&out[1], UiEvent::Problem { problem } if problem.count == 2));
    }

    #[test]
    fn coalesces_lines_and_problem_updates() {
        let batch = vec![
            UiEvent::Lines {
                pane: Pane::Build,
                lines: vec![Line::new("a", 'l')],
            },
            UiEvent::Lines {
                pane: Pane::Build,
                lines: vec![Line::new("b", 'l')],
            },
            UiEvent::Problem {
                problem: problem(1, 1),
            },
            UiEvent::Lines {
                pane: Pane::Editor,
                lines: vec![Line::new("c", 'l')],
            },
            UiEvent::Problem {
                problem: problem(1, 5),
            },
        ];
        let out = coalesce(batch);
        assert_eq!(out.len(), 3);
        let UiEvent::Lines { lines, .. } = &out[0] else {
            panic!()
        };
        assert_eq!(lines.len(), 2);
        let UiEvent::Problem { problem } = &out[1] else {
            panic!()
        };
        assert_eq!(problem.count, 5);
    }

    #[test]
    fn coalesces_search_results_of_the_same_search() {
        let file = |path: &str| FileMatches {
            path: path.into(),
            lines: Vec::new(),
        };
        let results = |id, path| UiEvent::SearchResults {
            id,
            files: vec![file(path)],
        };
        let out = coalesce(vec![results(1, "a"), results(1, "b"), results(2, "c")]);
        assert_eq!(out.len(), 2);
        let UiEvent::SearchResults { id: 1, files } = &out[0] else {
            panic!()
        };
        assert_eq!(files.len(), 2);
    }
}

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
pub enum Pane {
    Build,
    Run,
    Editor,
}

/// One console line. Short field names: there can be a lot of them.
#[derive(Debug, Clone, Serialize)]
pub struct Line {
    /// Text.
    pub t: String,
    /// Level: `v` verbose, `l` log, `d` display, `w` warning, `e` error, `f` fatal/crash,
    /// `c` command echo, `i` Fennec info.
    pub l: char,
    /// Unreal log category.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub c: Option<String>,
    /// Problem id, when the line produced or repeated a problem.
    #[serde(skip_serializing_if = "Option::is_none")]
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
    /// Something the user should know or act on (`key` is an i18n key).
    Notice {
        key: String,
        detail: Option<String>,
        action: Option<String>,
    },
}

/// One changed path, relative to the project root with `/` separators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileChange {
    pub path: String,
    /// `created`, `modified` or `removed`.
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
    let mut pending: Vec<UiEvent> = Vec::new();
    let mut last_flush = Instant::now();
    loop {
        match rx.recv_timeout(FLUSH_EVERY) {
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
        let guard = channel.lock().expect("channel");
        if let Some(ch) = guard.as_ref() {
            let batch = coalesce(std::mem::take(&mut pending));
            // A closed window drops the channel; events are simply lost.
            let _ = ch.send(batch);
            last_flush = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fennec_diagnostics::Diagnostic;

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

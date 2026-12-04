//! Follows `Saved/Logs/<Project>.log` (ADR-0003).
//!
//! Polling is used instead of file-system notifications: it is cheap at
//! 4 Hz (1 Hz when idle, see [`poll_interval`]), works the same on every OS, and copes with Unreal renaming the
//! previous log to `-backup-<date>.log` when a new session starts.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TailEvent {
    /// A new log file (new session), or the one found when tailing started.
    SessionStarted {
        replay: bool,
    },
    Lines(Vec<String>),
}

/// Incremental reader; [`LogTail::poll`] returns what was appended since the last call.
#[derive(Debug)]
pub struct LogTail {
    path: PathBuf,
    offset: u64,
    created: Option<SystemTime>,
    partial: Vec<u8>,
    started: bool,
    /// First bytes of the file. Unreal's first line carries the session start
    /// time, so a different head means a different file even when NTFS
    /// "tunneling" kept the old creation time.
    head: Vec<u8>,
}

const HEAD_LEN: usize = 64;

fn read_head(path: &Path, n: usize) -> Option<Vec<u8>> {
    let mut f = File::open(path).ok()?;
    let mut buf = vec![0u8; n];
    let mut read = 0;
    while read < n {
        match f.read(&mut buf[read..]) {
            Ok(0) => break,
            Ok(k) => read += k,
            Err(_) => return None,
        }
    }
    buf.truncate(read);
    Some(buf)
}

impl LogTail {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            offset: 0,
            created: None,
            partial: Vec::new(),
            started: false,
            head: Vec::new(),
        }
    }

    /// Skips what the file already holds: used when no session is running,
    /// so the previous session's log is not shown (only the current one is).
    pub fn at_end(path: impl Into<PathBuf>) -> Self {
        let mut t = Self::new(path);
        if let Some(meta) = File::open(&t.path).ok().and_then(|f| f.metadata().ok()) {
            t.started = true;
            t.offset = meta.len();
            t.created = meta.created().ok();
            t.head = read_head(&t.path, HEAD_LEN).unwrap_or_default();
        }
        t
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn poll(&mut self) -> Vec<TailEvent> {
        // Size from the open handle: on Windows, `fs::metadata` reads the
        // directory entry, which lags behind while Unreal keeps the log open
        // for writing. A stale size looked like a truncation (new session).
        let Ok(mut f) = File::open(&self.path) else {
            return Vec::new();
        };
        let Ok(meta) = f.metadata() else {
            return Vec::new();
        };
        let created = meta.created().ok();
        let len = meta.len();
        let mut events = Vec::new();

        let head_changed = || {
            !self.head.is_empty()
                && read_head(&self.path, self.head.len()).is_some_and(|h| h != self.head)
        };
        let replaced = self.started
            && (len < self.offset
                || (created.is_some() && created != self.created)
                || head_changed());
        if !self.started || replaced {
            events.push(TailEvent::SessionStarted {
                replay: !self.started,
            });
            self.started = true;
            self.offset = 0;
            self.partial.clear();
            self.created = created;
            // Forget the old file's head, or every later poll would see a
            // "different" head and start a new session again (endless loop).
            self.head.clear();
        }
        if len == self.offset {
            return events;
        }

        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return events;
        }
        let mut buf = Vec::with_capacity((len - self.offset) as usize);
        if f.read_to_end(&mut buf).is_err() {
            return events;
        }
        self.offset += buf.len() as u64;
        if self.head.len() < HEAD_LEN {
            self.head = read_head(&self.path, HEAD_LEN).unwrap_or_default();
        }

        self.partial.extend_from_slice(&buf);
        let Some(last_nl) = self.partial.iter().rposition(|&b| b == b'\n') else {
            return events;
        };
        let rest = self.partial.split_off(last_nl + 1);
        let complete = std::mem::replace(&mut self.partial, rest);
        let lines: Vec<String> = complete
            .split(|&b| b == b'\n')
            .filter(|l| !l.is_empty())
            .map(|l| String::from_utf8_lossy(l.strip_suffix(b"\r").unwrap_or(l)).into_owned())
            .collect();
        if !lines.is_empty() {
            events.push(TailEvent::Lines(lines));
        }
        events
    }
}

/// Poll interval while the editor runs or the file changed recently.
pub const FAST_POLL: Duration = Duration::from_millis(250);
/// Poll interval when nothing runs and the file is quiet.
pub const SLOW_POLL: Duration = Duration::from_secs(1);
/// How long after the last change the tail stays at [`FAST_POLL`].
pub const QUIET_AFTER: Duration = Duration::from_secs(10);

/// Time to wait before the next poll: fast while the editor runs or the file
/// changed less than [`QUIET_AFTER`] ago, slow otherwise. A new session is
/// still seen within [`SLOW_POLL`].
pub fn poll_interval(editor_running: bool, since_activity: Duration) -> Duration {
    if editor_running || since_activity < QUIET_AFTER {
        FAST_POLL
    } else {
        SLOW_POLL
    }
}

/// Runs a [`LogTail`] on a thread until the returned flag is cleared.
///
/// `editor_running` is a hint kept up to date by the editor monitor; the tail
/// also decides from the file's own activity (see [`poll_interval`]).
pub fn spawn_tail<F>(
    path: PathBuf,
    from_start: bool,
    editor_running: Arc<AtomicBool>,
    sink: F,
) -> Arc<AtomicBool>
where
    F: Fn(TailEvent) + Send + 'static,
{
    let running = Arc::new(AtomicBool::new(true));
    let flag = running.clone();
    let _ = std::thread::Builder::new()
        .name("fennec-log-tail".into())
        .spawn(move || {
            let mut tail = if from_start {
                LogTail::new(path)
            } else {
                LogTail::at_end(path)
            };
            let mut last_activity = Instant::now();
            while flag.load(Ordering::Relaxed) {
                for e in tail.poll() {
                    last_activity = Instant::now();
                    sink(e);
                }
                std::thread::sleep(poll_interval(
                    editor_running.load(Ordering::Relaxed),
                    last_activity.elapsed(),
                ));
            }
        });
    running
}

/// Whether a process holds the log open for writing (the editor is running).
/// Windows only; elsewhere returns `None` (unknown).
///
/// Prefer [`crate::editor_process::editor_running`], which only falls back to
/// this. The probe handle shares read and delete, so an editor starting up can
/// still rename the previous log to its backup; it cannot open the log for
/// writing during the instant the handle is open.
pub fn log_in_use(path: &Path) -> Option<bool> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_DELETE: u32 = 0x4;
        const ERROR_SHARING_VIOLATION: i32 = 32;
        if !path.exists() {
            return Some(false);
        }
        match std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
            .open(path)
        {
            Ok(_) => Some(false),
            Err(e) => Some(e.raw_os_error() == Some(ERROR_SHARING_VIOLATION)),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn append(path: &Path, s: &str) {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        f.write_all(s.as_bytes()).unwrap();
    }

    #[test]
    fn missing_file_then_replay_then_incremental() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("Game.log");
        let mut tail = LogTail::new(&p);
        assert!(tail.poll().is_empty());
        append(&p, "Log file open\r\nLogInit: a\r\nLogInit: par");
        assert_eq!(
            tail.poll(),
            vec![
                TailEvent::SessionStarted { replay: true },
                TailEvent::Lines(vec!["Log file open".into(), "LogInit: a".into()])
            ]
        );
        assert!(tail.poll().is_empty());
        append(&p, "tial\nLogInit: b\n");
        assert_eq!(
            tail.poll(),
            vec![TailEvent::Lines(vec![
                "LogInit: partial".into(),
                "LogInit: b".into()
            ])]
        );
    }

    #[test]
    fn truncation_starts_a_new_session() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("Game.log");
        append(&p, "old session line 1\nold session line 2\n");
        let mut tail = LogTail::new(&p);
        tail.poll();
        std::fs::write(&p, "new\n").unwrap();
        assert_eq!(
            tail.poll(),
            vec![
                TailEvent::SessionStarted { replay: false },
                TailEvent::Lines(vec!["new".into()])
            ]
        );
    }

    #[test]
    fn rename_and_recreate_starts_a_new_session() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("Game.log");
        append(
            &p,
            // Real logs are longer than the head (64 bytes).
            "Log file open, 12/01/26 16:00:00
first session, a line long enough to fill the head
",
        );
        let mut tail = LogTail::new(&p);
        tail.poll();
        std::fs::rename(&p, t.path().join("Game-backup.log")).unwrap();
        // Longer than the old file and, thanks to NTFS tunneling, possibly
        // with the same creation time: only the head tells them apart.
        append(
            &p,
            "Log file open, 12/01/26 16:05:00
second session, a longer first line, longer than the old one
",
        );
        let ev = tail.poll();
        assert_eq!(ev[0], TailEvent::SessionStarted { replay: false });
        assert_eq!(
            ev[1],
            TailEvent::Lines(vec![
                "Log file open, 12/01/26 16:05:00".into(),
                "second session, a longer first line, longer than the old one".into()
            ])
        );
        // The new session is detected once, not on every poll.
        assert!(tail.poll().is_empty());
        append(&p, "more\n");
        assert_eq!(tail.poll(), vec![TailEvent::Lines(vec!["more".into()])]);
    }

    #[test]
    fn at_end_skips_existing_content_but_sees_new_sessions() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("Game.log");
        append(
            &p,
            "Log file open, 12/01/26 10:00:00
old
",
        );
        let mut tail = LogTail::at_end(&p);
        assert!(tail.poll().is_empty());
        append(
            &p, "more
",
        );
        assert_eq!(tail.poll(), vec![TailEvent::Lines(vec!["more".into()])]);
        std::fs::write(
            &p,
            "Log file open, 12/01/26 11:00:00
",
        )
        .unwrap();
        assert_eq!(tail.poll()[0], TailEvent::SessionStarted { replay: false });
    }

    #[test]
    fn polls_fast_while_editor_runs_or_file_is_active() {
        let s = Duration::from_secs;
        assert_eq!(poll_interval(true, s(3600)), FAST_POLL);
        assert_eq!(poll_interval(false, s(0)), FAST_POLL);
        assert_eq!(
            poll_interval(false, QUIET_AFTER - Duration::from_millis(1)),
            FAST_POLL
        );
        assert_eq!(poll_interval(false, QUIET_AFTER), SLOW_POLL);
        assert_eq!(poll_interval(false, s(3600)), SLOW_POLL);
    }

    #[cfg(windows)]
    #[test]
    fn detects_writer() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("Game.log");
        append(&p, "x\n");
        assert_eq!(log_in_use(&p), Some(false));
        let _writer = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        assert_eq!(log_in_use(&p), Some(true));
    }
}

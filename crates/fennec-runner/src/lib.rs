//! Runs a [`CommandSpec`], streams its output line by line, and stops the
//! whole process tree on request (Windows Job Object, Unix process group).

pub mod terminal;
mod tree;

use fennec_core::CommandSpec;
use std::io::{BufRead, BufReader, Read};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcessEvent {
    Line {
        stream: Stream,
        text: String,
    },
    /// Always the last event. `killed` is true when [`ProcessHandle::kill`] was used.
    Exited {
        code: Option<i32>,
        killed: bool,
    },
}

struct Inner {
    pid: u32,
    tree: Mutex<tree::ProcessTree>,
    running: AtomicBool,
    killed: AtomicBool,
}

/// A running process. Cloning shares the same process.
#[derive(Clone)]
pub struct ProcessHandle(Arc<Inner>);

impl ProcessHandle {
    pub fn pid(&self) -> u32 {
        self.0.pid
    }

    pub fn is_running(&self) -> bool {
        self.0.running.load(Ordering::SeqCst)
    }

    /// Kills the process and every process it started.
    pub fn kill(&self) {
        if self.is_running() {
            self.0.killed.store(true, Ordering::SeqCst);
            self.0.tree.lock().expect("tree lock").kill();
        }
    }
}

/// Decodes a line of tool output. UTF-8 first; otherwise Windows-1252, which
/// is what most Windows tools fall back to.
fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    }
}

fn pump<R: Read + Send + 'static>(
    reader: R,
    stream: Stream,
    sink: Arc<dyn Fn(ProcessEvent) + Send + Sync>,
    done: mpsc::Sender<()>,
) {
    thread::spawn(move || {
        let mut r = BufReader::new(reader);
        let mut buf = Vec::with_capacity(256);
        loop {
            buf.clear();
            match r.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    while matches!(buf.last(), Some(b'\n' | b'\r')) {
                        buf.pop();
                    }
                    sink(ProcessEvent::Line {
                        stream,
                        text: decode(&buf),
                    });
                }
            }
        }
        let _ = done.send(());
    });
}

/// How long to keep reading output after the root process exited. Tools like
/// `mspdbsrv.exe` inherit the pipes and linger; we must not wait for them.
const DRAIN_GRACE: Duration = Duration::from_secs(2);

fn command(spec: &CommandSpec) -> Command {
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args)
        .current_dir(&spec.cwd)
        .envs(spec.env.iter().map(|(k, v)| (k, v)));
    tree::prepare(&mut cmd, spec.hide_window);
    cmd
}

fn start(
    mut cmd: Command,
    spec: &CommandSpec,
) -> std::io::Result<(std::process::Child, Arc<Inner>)> {
    let child = cmd.spawn()?;
    let tree = tree::ProcessTree::attach(&child, spec.kill_on_exit)?;
    let inner = Arc::new(Inner {
        pid: child.id(),
        tree: Mutex::new(tree),
        running: AtomicBool::new(true),
        killed: AtomicBool::new(false),
    });
    Ok((child, inner))
}

/// Starts the process. `sink` receives every line, then exactly one `Exited`.
/// Specs with a `log_file` do not capture stdout (the log is followed instead).
pub fn spawn<F>(spec: &CommandSpec, sink: F) -> std::io::Result<ProcessHandle>
where
    F: Fn(ProcessEvent) + Send + Sync + 'static,
{
    let sink: Arc<dyn Fn(ProcessEvent) + Send + Sync> = Arc::new(sink);
    let capture = spec.log_file.is_none();

    let mut cmd = command(spec);
    cmd.stdin(Stdio::null());
    if capture {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    } else {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
    }
    let (mut child, inner) = start(cmd, spec)?;

    let (done_tx, done_rx) = mpsc::channel();
    let mut pumps = 0;
    if let Some(out) = child.stdout.take() {
        pump(out, Stream::Stdout, sink.clone(), done_tx.clone());
        pumps += 1;
    }
    if let Some(err) = child.stderr.take() {
        pump(err, Stream::Stderr, sink.clone(), done_tx.clone());
        pumps += 1;
    }
    drop(done_tx);

    let waiter = inner.clone();
    thread::spawn(move || {
        let status = child.wait();
        let deadline = Instant::now() + DRAIN_GRACE;
        for _ in 0..pumps {
            let left = deadline.saturating_duration_since(Instant::now());
            if done_rx.recv_timeout(left).is_err() {
                break;
            }
        }
        waiter.running.store(false, Ordering::SeqCst);
        sink(ProcessEvent::Exited {
            code: status.ok().and_then(|s| s.code()),
            killed: waiter.killed.load(Ordering::SeqCst),
        });
    });

    Ok(ProcessHandle(inner))
}

/// A process whose stdin and stdout are the caller's: a protocol is spoken
/// on them (the debug host's DAP), nothing is read as lines.
pub struct PipedProcess {
    pub handle: ProcessHandle,
    pub stdin: ChildStdin,
    pub stdout: ChildStdout,
}

/// Starts the process in its own job like [`spawn`], with stdin and stdout
/// as pipes handed to the caller and stderr discarded. `on_exit` is called
/// once, when it has ended, with its exit code and whether
/// [`ProcessHandle::kill`] was used.
pub fn spawn_piped<F>(spec: &CommandSpec, on_exit: F) -> std::io::Result<PipedProcess>
where
    F: FnOnce(Option<i32>, bool) + Send + 'static,
{
    let mut cmd = command(spec);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let (mut child, inner) = start(cmd, spec)?;
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        inner.tree.lock().expect("tree lock").kill();
        return Err(std::io::Error::other("no pipes"));
    };
    let waiter = inner.clone();
    thread::spawn(move || {
        let status = child.wait();
        waiter.running.store(false, Ordering::SeqCst);
        on_exit(
            status.ok().and_then(|s| s.code()),
            waiter.killed.load(Ordering::SeqCst),
        );
    });
    Ok(PipedProcess {
        handle: ProcessHandle(inner),
        stdin,
        stdout,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(script: &str) -> CommandSpec {
        if cfg!(windows) {
            CommandSpec::new("cmd", ".").args(["/C", script])
        } else {
            CommandSpec::new("sh", ".").args(["-c", script])
        }
    }

    fn collect(spec: &CommandSpec) -> (ProcessHandle, mpsc::Receiver<ProcessEvent>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let h = spawn(spec, move |e| {
            let _ = tx.lock().unwrap().send(e);
        })
        .unwrap();
        (h, rx)
    }

    fn until_exit(rx: &mpsc::Receiver<ProcessEvent>) -> Vec<ProcessEvent> {
        let mut out = Vec::new();
        loop {
            let e = rx
                .recv_timeout(Duration::from_secs(20))
                .expect("process exits");
            let done = matches!(e, ProcessEvent::Exited { .. });
            out.push(e);
            if done {
                return out;
            }
        }
    }

    #[test]
    fn streams_lines_and_exit_code() {
        let (_h, rx) = collect(&shell("echo hello&& echo oops 1>&2&& exit 3"));
        let events = until_exit(&rx);
        assert!(events.contains(&ProcessEvent::Line {
            stream: Stream::Stdout,
            text: "hello".into()
        }));
        assert!(events.iter().any(|e| matches!(e,
            ProcessEvent::Line { stream: Stream::Stderr, text } if text.trim() == "oops")));
        assert_eq!(
            events.last(),
            Some(&ProcessEvent::Exited {
                code: Some(3),
                killed: false
            })
        );
    }

    #[test]
    fn env_is_passed() {
        let script = if cfg!(windows) {
            "echo %FENNEC_TEST%"
        } else {
            "echo $FENNEC_TEST"
        };
        let (_h, rx) = collect(&shell(script).env("FENNEC_TEST", "42"));
        let events = until_exit(&rx);
        assert!(events.contains(&ProcessEvent::Line {
            stream: Stream::Stdout,
            text: "42".into()
        }));
    }

    #[test]
    fn kill_stops_the_whole_tree() {
        // The shell starts a grandchild that would outlive a naive kill.
        let script = if cfg!(windows) {
            "ping -n 60 127.0.0.1 > nul"
        } else {
            "sleep 60 & sleep 60"
        };
        let (h, rx) = collect(&shell(script));
        std::thread::sleep(Duration::from_millis(300));
        assert!(h.is_running());
        let t = Instant::now();
        h.kill();
        let events = until_exit(&rx);
        assert!(matches!(
            events.last(),
            Some(ProcessEvent::Exited { killed: true, .. })
        ));
        assert!(t.elapsed() < Duration::from_secs(10));
        assert!(!h.is_running());
    }

    #[test]
    fn piped_hands_over_stdin_and_stdout_then_reports_the_exit() {
        use std::io::Write;
        // Echoes its stdin back, then exits with 4.
        let spec = if cfg!(windows) {
            CommandSpec::new("cmd", ".").args(["/C", "findstr x& exit 4"])
        } else {
            CommandSpec::new("sh", ".").args(["-c", "cat; exit 4"])
        };
        let (tx, rx) = mpsc::channel();
        let mut p = spawn_piped(&spec, move |code, killed| {
            let _ = tx.send((code, killed));
        })
        .unwrap();
        p.stdin.write_all(b"x1\nx2\n").unwrap();
        drop(p.stdin);
        let mut out = String::new();
        p.stdout.read_to_string(&mut out).unwrap();
        assert_eq!(out.lines().map(str::trim).collect::<Vec<_>>(), ["x1", "x2"]);
        let exit = rx.recv_timeout(Duration::from_secs(20)).unwrap();
        assert_eq!(exit, (Some(4), false));
        assert!(!p.handle.is_running());
    }

    #[test]
    fn piped_kill_is_reported() {
        let spec = if cfg!(windows) {
            CommandSpec::new("cmd", ".").args(["/C", "ping -n 60 127.0.0.1 > nul"])
        } else {
            CommandSpec::new("sh", ".").args(["-c", "sleep 60"])
        };
        let (tx, rx) = mpsc::channel();
        let p = spawn_piped(&spec, move |code, killed| {
            let _ = tx.send((code, killed));
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        p.handle.kill();
        let (_, killed) = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(killed);
    }

    #[test]
    fn decodes_windows_1252_fallback() {
        assert_eq!(decode(b"caf\xe9"), "caf\u{e9}");
        assert_eq!(decode("café".as_bytes()), "café");
    }
}

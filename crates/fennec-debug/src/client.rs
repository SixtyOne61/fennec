//! The client side of DAP, what Fennec uses to drive a debug adapter (the
//! debug host): numbered requests, each answered by the response with its
//! `request_seq` or by a timeout, events handed to a callback, and every
//! waiting request failed at once when the adapter goes away.
//!
//! One reader thread reads the adapter's output; requests are written by
//! whoever calls [`Client::request`], which blocks until its answer: call it
//! off the UI thread and never under a lock.

use crate::dap;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufReader, Read, Write};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    /// No answer in time; a late answer is dropped.
    Timeout(String),
    /// The adapter answered `success: false`, with its message.
    Failed(String),
    /// The adapter is gone (its output ended or could not be written).
    Closed(String),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClientError::Timeout(command) => {
                write!(f, "`{command}`: no answer from the debug host")
            }
            ClientError::Failed(message) => f.write_str(message),
            ClientError::Closed(why) => write!(f, "the debug host is gone ({why})"),
        }
    }
}

impl std::error::Error for ClientError {}

/// What the adapter sends besides responses.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Event {
        event: String,
        body: Value,
    },
    /// Its output ended (or broke): always the last message.
    Closed(String),
}

/// How long a request may wait for its answer. Starting a process or
/// attaching waits for its first stop (the host gives up after 60 s);
/// binding breakpoints may load PDB files.
pub fn timeout_for(command: &str) -> Duration {
    Duration::from_secs(match command {
        "launch" | "attach" => 90,
        "setBreakpoints" | "stackTrace" | "variables" | "scopes" => 60,
        "disconnect" | "terminate" => 20,
        _ => 15,
    })
}

type Answer = Result<Value, ClientError>;

#[derive(Default)]
struct Pending {
    waiting: HashMap<i64, Sender<Answer>>,
    /// Set once the adapter is gone: new requests fail at once.
    closed: Option<String>,
}

struct Shared {
    writer: Mutex<Option<Box<dyn Write + Send>>>,
    seq: AtomicI64,
    pending: Mutex<Pending>,
}

impl Shared {
    fn pending(&self) -> MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Fails every waiting request: the adapter is gone.
    fn close(&self, why: &str) {
        let waiting = {
            let mut p = self.pending();
            p.closed.get_or_insert_with(|| why.to_string());
            std::mem::take(&mut p.waiting)
        };
        for (_, tx) in waiting {
            let _ = tx.send(Err(ClientError::Closed(why.to_string())));
        }
    }
}

/// A DAP client over a reader (the adapter's stdout) and a writer (its
/// stdin). Cheap to clone; the reader thread ends with the adapter's output.
#[derive(Clone)]
pub struct Client {
    shared: Arc<Shared>,
}

impl Client {
    /// Starts reading `reader`. `on_message` gets the events in order, then
    /// one [`Incoming::Closed`]; it runs on the reader thread, so it must not
    /// wait for a request of this client.
    pub fn start<R, W, F>(reader: R, writer: W, on_message: F) -> Client
    where
        R: Read + Send + 'static,
        W: Write + Send + 'static,
        F: FnMut(Incoming) + Send + 'static,
    {
        let shared = Arc::new(Shared {
            writer: Mutex::new(Some(Box::new(writer))),
            seq: AtomicI64::new(1),
            pending: Mutex::default(),
        });
        let reading = shared.clone();
        let spawned = std::thread::Builder::new()
            .name("dap-client".into())
            .spawn(move || read_loop(BufReader::new(reader), &reading, on_message));
        if let Err(e) = spawned {
            shared.close(&format!("cannot start the reader: {e}"));
        }
        Client { shared }
    }

    /// Sends a request and waits for its answer: the response's `body`
    /// (`Null` when it has none).
    pub fn request(&self, command: &str, arguments: Value, timeout: Duration) -> Answer {
        let (tx, rx) = mpsc::channel();
        let seq = self.shared.seq.fetch_add(1, Ordering::Relaxed);
        {
            let mut p = self.shared.pending();
            if let Some(why) = &p.closed {
                return Err(ClientError::Closed(why.clone()));
            }
            p.waiting.insert(seq, tx);
        }
        let message = json!({
            "seq": seq,
            "type": "request",
            "command": command,
            "arguments": arguments,
        });
        let written = {
            let mut w = self.shared.writer.lock().unwrap_or_else(|p| p.into_inner());
            match w.as_mut() {
                Some(w) => dap::write_message(w, &message).map_err(|e| e.to_string()),
                None => Err("closed by Fennec".to_string()),
            }
        };
        if let Err(why) = written {
            self.shared.pending().waiting.remove(&seq);
            return Err(ClientError::Closed(why));
        }
        match rx.recv_timeout(timeout) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout) => {
                self.shared.pending().waiting.remove(&seq);
                Err(ClientError::Timeout(command.to_string()))
            }
            Err(RecvTimeoutError::Disconnected) => Err(ClientError::Closed("no answer".into())),
        }
    }

    /// [`Self::request`] with the timeout of [`timeout_for`].
    pub fn call(&self, command: &str, arguments: Value) -> Answer {
        self.request(command, arguments, timeout_for(command))
    }

    /// Closes the adapter's input (the debug host then ends its session as
    /// on `disconnect`). Its output is still read until it ends.
    pub fn close_input(&self) {
        self.shared
            .writer
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
    }
}

fn read_loop<R: Read>(
    mut input: BufReader<R>,
    shared: &Shared,
    mut on_message: impl FnMut(Incoming),
) {
    let why = loop {
        let message = match dap::read_message(&mut input) {
            Ok(Some(m)) => m,
            Ok(None) => break "its output ended".to_string(),
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                log::warn!("debug client: bad message: {e}");
                continue;
            }
            Err(e) => break e.to_string(),
        };
        match message.get("type").and_then(Value::as_str) {
            Some("response") => answer(shared, &message),
            Some("event") => on_message(Incoming::Event {
                event: message
                    .get("event")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                body: message.get("body").cloned().unwrap_or(Value::Null),
            }),
            // Reverse requests (`runInTerminal`...) are not supported.
            other => log::debug!("debug client: ignored message of type {other:?}"),
        }
    };
    shared.close(&why);
    on_message(Incoming::Closed(why));
}

fn answer(shared: &Shared, message: &Value) {
    let Some(seq) = message.get("request_seq").and_then(Value::as_i64) else {
        return;
    };
    // Gone: it timed out.
    let Some(tx) = shared.pending().waiting.remove(&seq) else {
        log::debug!("debug client: late answer to request {seq}");
        return;
    };
    let answer = if message.get("success").and_then(Value::as_bool) == Some(true) {
        Ok(message.get("body").cloned().unwrap_or(Value::Null))
    } else {
        Err(ClientError::Failed(
            message
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("request failed")
                .to_string(),
        ))
    };
    let _ = tx.send(answer);
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;

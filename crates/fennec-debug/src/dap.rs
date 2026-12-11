//! Debug Adapter Protocol framing: each message is `Content-Length: <n>`,
//! an empty line (`\r\n\r\n`), then `n` bytes of JSON. Hand-written on
//! `serde_json`, like the MCP protocol of `fennec-mcp`.

use serde_json::{Map, Value, json};
use std::io::{self, BufRead, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};

/// Largest body accepted: a DAP request is small; a bigger length is a
/// corrupt stream, not something to allocate.
pub const MAX_BODY: usize = 16 * 1024 * 1024;

/// Reads one message. `Ok(None)` at the end of the stream (before a header).
/// A body that is not JSON gives `InvalidData` once its bytes are consumed,
/// so the caller may log it and read the next message.
pub fn read_message<R: BufRead>(input: &mut R) -> io::Result<Option<Value>> {
    let mut length: Option<usize> = None;
    let mut line = String::new();
    let mut any_header = false;
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            if any_header {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "stream ended inside a header",
                ));
            }
            return Ok(None);
        }
        let header = line.trim_end_matches(['\r', '\n']);
        if header.is_empty() {
            if any_header {
                break;
            }
            // Blank lines between messages are tolerated.
            continue;
        }
        any_header = true;
        if let Some((name, value)) = header.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok();
        }
    }
    let length = length.ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "message without Content-Length")
    })?;
    if length > MAX_BODY {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("message of {length} bytes"),
        ));
    }
    let mut body = vec![0; length];
    input.read_exact(&mut body)?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Writes one message and flushes.
pub fn write_message<W: Write>(output: &mut W, message: &Value) -> io::Result<()> {
    let body = message.to_string();
    write!(output, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    output.flush()
}

/// A request from the client.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub seq: i64,
    pub command: String,
    /// `{}` when the request has none.
    pub arguments: Value,
}

impl Request {
    /// The request in `message`; `Err` for anything that is not a request
    /// (with the `seq` to answer, when there is one).
    pub fn parse(message: &Value) -> Result<Request, (Option<i64>, String)> {
        let seq = message.get("seq").and_then(Value::as_i64);
        if message.get("type").and_then(Value::as_str) != Some("request") {
            return Err((seq, "not a request".into()));
        }
        let command = message
            .get("command")
            .and_then(Value::as_str)
            .ok_or((seq, "request without a command".to_string()))?;
        Ok(Request {
            seq: seq.unwrap_or(0),
            command: command.to_string(),
            arguments: message
                .get("arguments")
                .cloned()
                .filter(Value::is_object)
                .unwrap_or_else(|| Value::Object(Map::new())),
        })
    }

    pub fn str_arg(&self, name: &str) -> Option<&str> {
        self.arguments.get(name).and_then(Value::as_str)
    }

    pub fn i64_arg(&self, name: &str) -> Option<i64> {
        self.arguments.get(name).and_then(Value::as_i64)
    }

    pub fn bool_arg(&self, name: &str) -> Option<bool> {
        self.arguments.get(name).and_then(Value::as_bool)
    }
}

/// The writing side: numbers the messages and writes each one whole, from
/// any thread.
pub struct Out {
    output: Mutex<Box<dyn Write + Send>>,
    seq: AtomicI64,
}

impl Out {
    pub fn new(output: Box<dyn Write + Send>) -> Self {
        Self {
            output: Mutex::new(output),
            seq: AtomicI64::new(1),
        }
    }

    fn send(&self, mut message: Value) {
        message["seq"] = json!(self.seq.fetch_add(1, Ordering::Relaxed));
        let mut output = self.output.lock().unwrap_or_else(|p| p.into_inner());
        if let Err(e) = write_message(&mut *output, &message) {
            log::warn!("debug host: cannot write a message: {e}");
        }
    }

    /// Answers `request`: its body on success, its message on failure.
    pub fn respond(&self, request_seq: i64, command: &str, result: Result<Value, String>) {
        let mut message = json!({
            "type": "response",
            "request_seq": request_seq,
            "command": command,
            "success": result.is_ok(),
        });
        match result {
            Ok(Value::Null) => {}
            Ok(body) => message["body"] = body,
            Err(text) => message["message"] = json!(text),
        }
        self.send(message);
    }

    pub fn event(&self, event: &str, body: Value) {
        let mut message = json!({ "type": "event", "event": event });
        if !body.is_null() {
            message["body"] = body;
        }
        self.send(message);
    }
}

#[cfg(test)]
#[path = "dap_tests.rs"]
mod tests;

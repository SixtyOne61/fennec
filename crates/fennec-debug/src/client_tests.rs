use super::*;
use std::io;
use std::sync::mpsc::Receiver;
use std::thread;

/// One end of an in-memory pipe: what is written as one chunk is read in
/// one or more reads; the reader sees the end once the writer is dropped.
struct PipeReader {
    rx: Receiver<Vec<u8>>,
    buf: Vec<u8>,
    pos: usize,
}

impl Read for PipeReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.pos == self.buf.len() {
            match self.rx.recv() {
                Ok(chunk) => {
                    self.buf = chunk;
                    self.pos = 0;
                }
                Err(_) => return Ok(0),
            }
        }
        let n = out.len().min(self.buf.len() - self.pos);
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

struct PipeWriter(Sender<Vec<u8>>);

impl Write for PipeWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .send(buf.to_vec())
            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn pipe() -> (PipeWriter, PipeReader) {
    let (tx, rx) = mpsc::channel();
    (
        PipeWriter(tx),
        PipeReader {
            rx,
            buf: Vec::new(),
            pos: 0,
        },
    )
}

/// The adapter's side of a client under test.
struct Adapter {
    requests: BufReader<PipeReader>,
    out: PipeWriter,
}

impl Adapter {
    fn next_request(&mut self) -> Option<Value> {
        dap::read_message(&mut self.requests).unwrap()
    }

    fn send(&mut self, message: &Value) {
        dap::write_message(&mut self.out, message).unwrap();
    }

    /// Sends `message` one byte per write: the client reads it in pieces.
    fn send_bytewise(&mut self, message: &Value) {
        let body = message.to_string();
        let framed = format!("Content-Length: {}\r\n\r\n{body}", body.len());
        for b in framed.bytes() {
            self.out.write_all(&[b]).unwrap();
        }
    }

    fn respond(&mut self, request: &Value, body: Value) {
        self.send(&json!({
            "seq": 0, "type": "response", "request_seq": request["seq"],
            "command": request["command"], "success": true, "body": body,
        }));
    }
}

/// A client wired to an adapter; the client's messages come out of the
/// returned receiver.
fn connect() -> (Client, Adapter, Receiver<Incoming>) {
    let (to_adapter, adapter_in) = pipe();
    let (adapter_out, from_adapter) = pipe();
    let (tx, rx) = mpsc::channel();
    let client = Client::start(from_adapter, to_adapter, move |m| {
        let _ = tx.send(m);
    });
    let adapter = Adapter {
        requests: BufReader::new(adapter_in),
        out: adapter_out,
    };
    (client, adapter, rx)
}

const SHORT: Duration = Duration::from_secs(10);

#[test]
fn a_request_gets_the_body_of_its_response_even_read_in_pieces() {
    let (client, mut adapter, events) = connect();
    let server = thread::spawn(move || {
        let request = adapter.next_request().unwrap();
        assert_eq!(request["type"], "request");
        assert_eq!(request["command"], "threads");
        assert_eq!(request["arguments"], json!({"a": 1}));
        adapter.send_bytewise(&json!({"seq": 1, "type": "event", "event": "output",
                                      "body": {"output": "héllo\n"}}));
        adapter.send_bytewise(&json!({
            "seq": 2, "type": "response", "request_seq": request["seq"],
            "command": "threads", "success": true, "body": {"threads": []},
        }));
        adapter
    });
    let body = client.request("threads", json!({"a": 1}), SHORT).unwrap();
    assert_eq!(body, json!({"threads": []}));
    assert_eq!(
        events.recv_timeout(SHORT).unwrap(),
        Incoming::Event {
            event: "output".into(),
            body: json!({"output": "héllo\n"})
        }
    );
    drop(server.join().unwrap());
    assert!(matches!(
        events.recv_timeout(SHORT).unwrap(),
        Incoming::Closed(_)
    ));
}

#[test]
fn answers_in_another_order_reach_their_own_requests() {
    let (client, mut adapter, _events) = connect();
    let server = thread::spawn(move || {
        let a = adapter.next_request().unwrap();
        let b = adapter.next_request().unwrap();
        // Last asked, first answered.
        adapter.respond(&b, json!({"for": b["command"]}));
        adapter.respond(&a, json!({"for": a["command"]}));
        adapter
    });
    let first = client.clone();
    let one = thread::spawn(move || first.request("first", json!({}), SHORT));
    // The second request is written after the first.
    thread::sleep(Duration::from_millis(100));
    let two = client.request("second", json!({}), SHORT).unwrap();
    assert_eq!(two, json!({"for": "second"}));
    assert_eq!(one.join().unwrap().unwrap(), json!({"for": "first"}));
    drop(server.join().unwrap());
}

#[test]
fn a_failed_response_gives_its_message_and_a_response_without_body_null() {
    let (client, mut adapter, _events) = connect();
    let server = thread::spawn(move || {
        let r = adapter.next_request().unwrap();
        adapter.send(
            &json!({"seq": 1, "type": "response", "request_seq": r["seq"],
                             "command": "evaluate", "success": false, "message": "not supported"}),
        );
        let r = adapter.next_request().unwrap();
        adapter.send(
            &json!({"seq": 2, "type": "response", "request_seq": r["seq"],
                             "command": "configurationDone", "success": true}),
        );
        adapter
    });
    assert_eq!(
        client.request("evaluate", json!({}), SHORT),
        Err(ClientError::Failed("not supported".into()))
    );
    assert_eq!(
        client.request("configurationDone", json!({}), SHORT),
        Ok(Value::Null)
    );
    drop(server.join().unwrap());
}

#[test]
fn a_request_without_answer_times_out_and_its_late_answer_is_dropped() {
    let (client, mut adapter, _events) = connect();
    let (late_tx, late_rx) = mpsc::channel::<()>();
    let server = thread::spawn(move || {
        let slow = adapter.next_request().unwrap();
        // Answered only after the client gave up.
        late_rx.recv().unwrap();
        adapter.respond(&slow, json!("late"));
        let next = adapter.next_request().unwrap();
        adapter.respond(&next, json!("on time"));
        adapter
    });
    assert_eq!(
        client.request("pause", json!({}), Duration::from_millis(200)),
        Err(ClientError::Timeout("pause".into()))
    );
    late_tx.send(()).unwrap();
    assert_eq!(
        client.request("threads", json!({}), SHORT),
        Ok(json!("on time"))
    );
    drop(server.join().unwrap());
}

#[test]
fn the_adapter_dying_mid_request_fails_it_and_every_later_one() {
    let (client, mut adapter, events) = connect();
    let server = thread::spawn(move || {
        let _ = adapter.next_request().unwrap();
        // Dies without answering: its output ends.
    });
    let started = std::time::Instant::now();
    let answer = client.request("launch", json!({}), Duration::from_secs(60));
    assert!(matches!(answer, Err(ClientError::Closed(_))), "{answer:?}");
    assert!(started.elapsed() < SHORT, "not waited for the timeout");
    server.join().unwrap();
    assert!(matches!(
        events.recv_timeout(SHORT).unwrap(),
        Incoming::Closed(_)
    ));
    assert!(matches!(
        client.request("threads", json!({}), SHORT),
        Err(ClientError::Closed(_))
    ));
}

#[test]
fn closing_the_input_ends_the_adapters_stdin() {
    let (client, mut adapter, _events) = connect();
    client.close_input();
    assert!(adapter.next_request().is_none());
    assert!(matches!(
        client.request("threads", json!({}), SHORT),
        Err(ClientError::Closed(_))
    ));
}

#[test]
fn bad_messages_and_reverse_requests_are_skipped() {
    let (client, mut adapter, events) = connect();
    let server = thread::spawn(move || {
        let r = adapter.next_request().unwrap();
        adapter
            .out
            .write_all(b"Content-Length: 5\r\n\r\n{bad}")
            .unwrap();
        adapter.send(&json!({"seq": 1, "type": "request", "command": "runInTerminal"}));
        adapter.send(&json!({"seq": 2, "type": "event", "event": "initialized"}));
        adapter.respond(&r, json!({}));
        adapter
    });
    assert_eq!(
        client.request("initialize", json!({}), SHORT),
        Ok(json!({}))
    );
    assert_eq!(
        events.recv_timeout(SHORT).unwrap(),
        Incoming::Event {
            event: "initialized".into(),
            body: Value::Null
        }
    );
    drop(server.join().unwrap());
}

#[test]
fn starting_and_attaching_wait_longer_than_other_requests() {
    assert!(timeout_for("launch") > timeout_for("setBreakpoints"));
    assert_eq!(timeout_for("attach"), timeout_for("launch"));
    assert!(timeout_for("setBreakpoints") > timeout_for("continue"));
    assert!(timeout_for("launch") > Duration::from_secs(60));
}

use super::*;
use std::io::Cursor;
use std::sync::Arc;

fn framed(body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

#[test]
fn reads_messages_one_after_the_other() {
    let text = framed(r#"{"seq":1,"type":"request","command":"initialize"}"#)
        + &framed(r#"{"seq":2,"type":"request","command":"threads"}"#);
    let mut input = Cursor::new(text.into_bytes());
    let first = read_message(&mut input).unwrap().unwrap();
    let second = read_message(&mut input).unwrap().unwrap();
    assert_eq!(first["command"], "initialize");
    assert_eq!(second["command"], "threads");
    assert!(read_message(&mut input).unwrap().is_none());
}

#[test]
fn header_names_are_case_insensitive_and_other_headers_ignored() {
    let body = r#"{"a":"é"}"#;
    let text = format!(
        "content-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
        body.len()
    );
    let message = read_message(&mut Cursor::new(text.into_bytes()))
        .unwrap()
        .unwrap();
    assert_eq!(message["a"], "é");
}

#[test]
fn a_bad_body_is_skipped_and_the_next_message_read() {
    let text = framed("{not json") + &framed(r#"{"ok":true}"#);
    let mut input = Cursor::new(text.into_bytes());
    let error = read_message(&mut input).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert_eq!(read_message(&mut input).unwrap().unwrap()["ok"], true);
}

#[test]
fn a_missing_length_or_a_cut_stream_is_an_error() {
    let mut input = Cursor::new(b"X-Other: 1\r\n\r\n{}".to_vec());
    assert!(read_message(&mut input).is_err());
    let mut input = Cursor::new(b"Content-Length: 10\r\n\r\n{}".to_vec());
    assert!(read_message(&mut input).is_err());
    let mut input = Cursor::new(b"Content-Length: 99999999999\r\n\r\n".to_vec());
    assert!(read_message(&mut input).is_err());
}

#[test]
fn write_then_read_round_trips() {
    let mut bytes = Vec::new();
    let message = json!({"type": "event", "event": "output", "body": {"output": "a\r\nb"}});
    write_message(&mut bytes, &message).unwrap();
    assert!(bytes.starts_with(b"Content-Length: "));
    let back = read_message(&mut Cursor::new(bytes)).unwrap().unwrap();
    assert_eq!(back, message);
}

#[test]
fn requests_are_parsed_with_default_arguments() {
    let request =
        Request::parse(&json!({"seq": 4, "type": "request", "command": "threads"})).unwrap();
    assert_eq!(request.seq, 4);
    assert_eq!(request.command, "threads");
    assert_eq!(request.arguments, json!({}));
    let request = Request::parse(&json!({
        "seq": 5, "type": "request", "command": "attach", "arguments": {"processId": 12}
    }))
    .unwrap();
    assert_eq!(request.i64_arg("processId"), Some(12));
    assert_eq!(
        Request::parse(&json!({"seq": 6, "type": "response"})),
        Err((Some(6), "not a request".to_string()))
    );
    assert!(Request::parse(&json!({"type": "request"})).is_err());
}

/// A `Write` that keeps what it got, for `Out`.
#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn out_numbers_responses_and_events() {
    let sink = Sink::default();
    let out = Out::new(Box::new(sink.clone()));
    out.respond(3, "threads", Ok(json!({"threads": []})));
    out.respond(4, "evaluate", Err("not supported".into()));
    out.event("initialized", Value::Null);
    let bytes = sink.0.lock().unwrap().clone();
    let mut input = Cursor::new(bytes);
    let a = read_message(&mut input).unwrap().unwrap();
    let b = read_message(&mut input).unwrap().unwrap();
    let c = read_message(&mut input).unwrap().unwrap();
    assert_eq!(
        a,
        json!({"type": "response", "request_seq": 3, "command": "threads",
               "success": true, "body": {"threads": []}, "seq": 1})
    );
    assert_eq!(b["success"], false);
    assert_eq!(b["message"], "not supported");
    assert_eq!(b["seq"], 2);
    assert_eq!(
        c,
        json!({"type": "event", "event": "initialized", "seq": 3})
    );
}

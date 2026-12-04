//! `fennec mcp` as an agent runs it: a spawned child with redirected
//! stdin/stdout, here with no Fennec serving its pipe.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

#[test]
fn fennec_mcp_answers_without_a_running_fennec() {
    let pipe = format!(r"\\.\pipe\fennec-mcp-cli-test-{}", std::process::id());
    let mut child = Command::new(env!("CARGO_BIN_EXE_fennec"))
        .arg("mcp")
        .env("FENNEC_MCP_PIPE", &pipe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn fennec mcp");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut ask = |line: &str| -> serde_json::Value {
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
        let mut answer = String::new();
        stdout.read_line(&mut answer).unwrap();
        serde_json::from_str(&answer).expect("one JSON answer per line")
    };

    let init = ask(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#,
    );
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["name"], "fennec");
    // A notification gets no answer: the next line answers the next request.
    stdin_note(&mut ask);
    let list = ask(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    assert!(list["result"]["tools"].as_array().unwrap().len() >= 8);
    let call = ask(
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"problems","arguments":{}}}"#,
    );
    assert_eq!(call["id"], 3);
    assert_eq!(call["result"]["isError"], true);
    let text = call["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("Fennec is not reachable"), "{text}");

    drop(ask);
    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success());
}

/// Sends `notifications/initialized` then checks the server is still in step
/// with a ping.
fn stdin_note(ask: &mut impl FnMut(&str) -> serde_json::Value) {
    // `ask` reads one line: pair the notification with a ping on one write.
    let pong = ask(concat!(
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":"p","method":"ping"}"#
    ));
    assert_eq!(pong["id"], "p");
}

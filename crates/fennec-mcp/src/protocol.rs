//! MCP over stdio: JSON-RPC 2.0, one message per line (no embedded
//! newlines). Hand-written on `serde_json`; only what a tools-only server
//! needs: `initialize`, `ping`, `tools/list`, `tools/call`. Notifications
//! (`notifications/initialized`, `notifications/cancelled`...) are ignored.

use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

/// Protocol revisions this server speaks, newest first. A client asking for
/// one of them gets it back; any other gets the newest (MCP version
/// negotiation: the client then decides whether it can go on).
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;

/// What a tool call gave: Markdown text, and whether it is an error
/// (`isError` of the MCP result: the agent sees it, the call did not fail).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutcome {
    pub text: String,
    pub is_error: bool,
}

impl ToolOutcome {
    pub fn ok(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_error: false,
        }
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_error: true,
        }
    }
}

/// Runs a tool: over the pipe in `fennec mcp`, directly in tests.
pub trait ToolCaller {
    fn call(&self, tool: &str, arguments: &Value) -> ToolOutcome;
}

/// Serves MCP until `input` ends. Each line is a message; each answer is
/// written on one line and flushed.
pub fn serve<R: BufRead, W: Write>(
    input: R,
    mut output: W,
    caller: &dyn ToolCaller,
) -> io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if let Some(answer) = handle_line(&line, caller) {
            output.write_all(answer.as_bytes())?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

/// The answer to one line, if it calls for one.
pub fn handle_line(line: &str, caller: &dyn ToolCaller) -> Option<String> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let answer = match serde_json::from_str::<Value>(line) {
        Ok(Value::Array(batch)) => {
            // Batches were dropped in 2025-06-18; older clients may send one.
            let answers: Vec<Value> = batch
                .into_iter()
                .filter_map(|m| handle(m, caller))
                .collect();
            if answers.is_empty() {
                return None;
            }
            Value::Array(answers)
        }
        Ok(message) => handle(message, caller)?,
        Err(e) => error(Value::Null, PARSE_ERROR, &format!("parse error: {e}")),
    };
    Some(answer.to_string())
}

/// The answer to one message; `None` for notifications and responses.
pub fn handle(message: Value, caller: &dyn ToolCaller) -> Option<Value> {
    let Value::Object(m) = message else {
        return Some(error(Value::Null, INVALID_REQUEST, "invalid request"));
    };
    let Some(method) = m.get("method").and_then(Value::as_str) else {
        // A response to a request we never send, or garbage with an id.
        return m
            .get("id")
            .filter(|_| !m.contains_key("result") && !m.contains_key("error"))
            .map(|id| error(id.clone(), INVALID_REQUEST, "invalid request"));
    };
    // No id: a notification, never answered.
    let id = m.get("id")?.clone();
    let params = m.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => result(id, initialize(&params)),
        "ping" => result(id, json!({})),
        "tools/list" => result(id, json!({ "tools": crate::tools::definitions() })),
        "tools/call" => match call(&params, caller) {
            Ok(r) => result(id, r),
            Err(message) => error(id, INVALID_PARAMS, &message),
        },
        _ => error(id, METHOD_NOT_FOUND, &format!("method not found: {method}")),
    })
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = asked
        .filter(|v| PROTOCOL_VERSIONS.contains(v))
        .unwrap_or(PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": {
            "name": "fennec",
            "title": "Fennec",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "instructions": "Read-only view of what the running Fennec IDE knows about the Unreal / .NET projects open in its windows: deduplicated problems, the live Unreal editor log, the last build output, the symbol index and semantic search. Locations are given as path:line. Fennec must be running with Settings > General > \"Allow external agents (MCP)\" on.",
    })
}

fn call(params: &Value, caller: &dyn ToolCaller) -> Result<Value, String> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or("missing tool name")?;
    if !crate::tools::is_tool(name) {
        return Err(format!("unknown tool: {name}"));
    }
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(a @ Value::Object(_)) => a.clone(),
        Some(_) => return Err("`arguments` must be an object".into()),
    };
    let out = caller.call(name, &arguments);
    Ok(json!({
        "content": [{ "type": "text", "text": out.text }],
        "isError": out.is_error,
    }))
}

fn result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Echo(RefCell<Vec<(String, Value)>>);

    impl ToolCaller for Echo {
        fn call(&self, tool: &str, arguments: &Value) -> ToolOutcome {
            self.0.borrow_mut().push((tool.into(), arguments.clone()));
            if tool == "outline" {
                ToolOutcome::error("the code index is off")
            } else {
                ToolOutcome::ok(format!("called {tool}"))
            }
        }
    }

    fn ask(line: &str) -> Value {
        serde_json::from_str(&handle_line(line, &Echo::default()).expect("an answer")).unwrap()
    }

    #[test]
    fn initialize_negotiates_the_version() {
        let r = ask(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
        );
        assert_eq!(r["id"], 1);
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(r["result"]["serverInfo"]["name"], "fennec");
        assert!(r["result"]["capabilities"]["tools"].is_object());
        let r = ask(
            r#"{"jsonrpc":"2.0","id":"a","method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#,
        );
        assert_eq!(r["id"], "a");
        assert_eq!(r["result"]["protocolVersion"], PROTOCOL_VERSIONS[0]);
    }

    #[test]
    fn notifications_and_responses_get_no_answer() {
        let echo = Echo::default();
        assert!(
            handle_line(
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
                &echo
            )
            .is_none()
        );
        assert!(
            handle_line(
                r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":3}}"#,
                &echo
            )
            .is_none()
        );
        assert!(handle_line(r#"{"jsonrpc":"2.0","id":4,"result":{}}"#, &echo).is_none());
        assert!(handle_line("   ", &echo).is_none());
    }

    #[test]
    fn ping_unknown_methods_and_garbage() {
        assert_eq!(
            ask(r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#)["result"],
            json!({})
        );
        let r = ask(r#"{"jsonrpc":"2.0","id":3,"method":"resources/list"}"#);
        assert_eq!(r["error"]["code"], METHOD_NOT_FOUND);
        let r = ask("{not json");
        assert_eq!(r["error"]["code"], PARSE_ERROR);
        assert_eq!(r["id"], Value::Null);
        assert_eq!(ask("42")["error"]["code"], INVALID_REQUEST);
    }

    #[test]
    fn tools_list_has_schemas_and_read_only_hints() {
        let r = ask(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
        let tools = r["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        for n in [
            "list_projects",
            "problems",
            "editor_log",
            "build_output",
            "find_definition",
            "who_includes",
            "outline",
            "semantic_search",
        ] {
            assert!(names.contains(&n), "{n} missing");
        }
        for t in tools {
            assert_eq!(t["inputSchema"]["type"], "object", "{}", t["name"]);
            assert_eq!(t["annotations"]["readOnlyHint"], true);
            assert!(t["description"].as_str().is_some_and(|d| !d.is_empty()));
        }
    }

    #[test]
    fn tools_call_forwards_and_wraps_the_result() {
        let echo = Echo::default();
        let line = r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"problems","arguments":{"min_severity":"error"}}}"#;
        let r: Value = serde_json::from_str(&handle_line(line, &echo).unwrap()).unwrap();
        assert_eq!(r["result"]["content"][0]["type"], "text");
        assert_eq!(r["result"]["content"][0]["text"], "called problems");
        assert_eq!(r["result"]["isError"], false);
        assert_eq!(
            echo.0.borrow()[0],
            ("problems".into(), json!({"min_severity":"error"}))
        );

        // Missing arguments are an empty object; tool errors stay results.
        let line = r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"outline"}}"#;
        let r: Value = serde_json::from_str(&handle_line(line, &echo).unwrap()).unwrap();
        assert_eq!(r["result"]["isError"], true);
        assert_eq!(echo.0.borrow()[1].1, json!({}));
    }

    #[test]
    fn tools_call_rejects_unknown_tools_and_bad_arguments() {
        let r = ask(r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"build"}}"#);
        assert_eq!(r["error"]["code"], INVALID_PARAMS);
        let r = ask(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"problems","arguments":[1]}}"#,
        );
        assert_eq!(r["error"]["code"], INVALID_PARAMS);
    }

    #[test]
    fn serve_answers_line_by_line_and_handles_batches() {
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "\n",
            r#"[{"jsonrpc":"2.0","id":2,"method":"ping"},{"jsonrpc":"2.0","method":"x"}]"#,
            "\n"
        );
        let mut out = Vec::new();
        serve(input.as_bytes(), &mut out, &Echo::default()).unwrap();
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(serde_json::from_str::<Value>(lines[0]).unwrap()["id"], 1);
        let batch: Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(batch.as_array().unwrap().len(), 1);
    }
}

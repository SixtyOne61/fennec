//! Streaming chat completions (OpenAI-compatible, server-sent events): the
//! tokens reach the caller as they come, and a cancel stops the stream at once.

use super::prompt::ChatMessage;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

/// An answer is one request, at most this long.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// Longest answer asked for, in tokens (the prompts ask for about 200 words).
const MAX_TOKENS: u32 = 1_200;
/// How often the stream loop looks at the cancel flag.
const POLL: Duration = Duration::from_millis(15);

/// Cancels the explanation it was given to. Cloning shares the flag.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The model ended its answer.
    Finished,
    /// Stopped by the user: what came before was delivered.
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ChatError(pub String);

enum Msg {
    Token(String),
    Done,
    Failed(String),
}

/// What one line of the event stream says.
#[derive(Debug, PartialEq, Eq)]
enum Line {
    Token(String),
    Done,
    Failed(String),
    Nothing,
}

fn parse_line(line: &str) -> Line {
    let Some(data) = line.strip_prefix("data:") else {
        return Line::Nothing;
    };
    let data = data.trim();
    if data == "[DONE]" {
        return Line::Done;
    }
    let Ok(v) = serde_json::from_str::<Value>(data) else {
        return Line::Nothing;
    };
    if let Some(e) = v.get("error") {
        let message = e["message"]
            .as_str()
            .or_else(|| e.as_str())
            .unwrap_or("error");
        return Line::Failed(message.to_string());
    }
    // `reasoning_content` is thinking, never shown.
    match v["choices"][0]["delta"]["content"].as_str() {
        Some(t) if !t.is_empty() => Line::Token(t.to_string()),
        _ => Line::Nothing,
    }
}

/// Streams the answer to `messages` from `{base_url}/chat/completions`,
/// calling `on_token` for each piece of text, in order. Returns when the model
/// is done, or at once when `cancel` is set.
///
/// The request runs in its own thread, so a cancel does not wait for the
/// server (a prompt being processed, a slow first token): the connection is
/// dropped, and the server stops generating when it notices.
pub fn stream_chat(
    http: &reqwest::blocking::Client,
    base_url: &str,
    api_key: Option<&str>,
    model: Option<&str>,
    messages: &[ChatMessage],
    cancel: &CancelToken,
    on_token: &mut dyn FnMut(&str),
) -> Result<Outcome, ChatError> {
    let mut body = json!({
        "messages": messages,
        "stream": true,
        "temperature": 0.2,
        "max_tokens": MAX_TOKENS,
    });
    if let Some(m) = model {
        body["model"] = json!(m);
    }
    let mut request = http
        .post(format!("{base_url}/chat/completions"))
        .timeout(REQUEST_TIMEOUT)
        .json(&body);
    if let Some(key) = api_key {
        request = request.bearer_auth(key);
    }
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("fennec-ai-stream".into())
        .spawn(move || read_stream(request, tx))
        .map_err(|e| ChatError(e.to_string()))?;
    loop {
        if cancel.is_cancelled() {
            return Ok(Outcome::Cancelled);
        }
        match rx.recv_timeout(POLL) {
            Ok(Msg::Token(t)) => on_token(&t),
            Ok(Msg::Done) => return Ok(Outcome::Finished),
            Ok(Msg::Failed(e)) => return Err(ChatError(e)),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            // The thread ended without a word: the stream is over.
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(Outcome::Finished),
        }
    }
}

fn read_stream(request: reqwest::blocking::RequestBuilder, tx: mpsc::Sender<Msg>) {
    let response = match request.send() {
        Ok(r) => r,
        Err(e) => {
            let _ = tx.send(Msg::Failed(e.to_string()));
            return;
        }
    };
    let status = response.status();
    if !status.is_success() {
        let text = response.text().unwrap_or_default();
        let text: String = text.chars().take(300).collect();
        let _ = tx.send(Msg::Failed(format!("HTTP {status}: {text}")));
        return;
    }
    for line in BufReader::new(response).lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                let _ = tx.send(Msg::Failed(e.to_string()));
                return;
            }
        };
        let msg = match parse_line(&line) {
            Line::Token(t) => Msg::Token(t),
            Line::Done => Msg::Done,
            Line::Failed(e) => Msg::Failed(e),
            Line::Nothing => continue,
        };
        let end = !matches!(msg, Msg::Token(_));
        // Nobody listens any more (cancelled): stop reading, which drops
        // the connection.
        if tx.send(msg).is_err() || end {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_line_gives_its_text() {
        let l = r#"data: {"choices":[{"delta":{"content":"Hel"}}]}"#;
        assert_eq!(parse_line(l), Line::Token("Hel".into()));
        assert_eq!(parse_line("data:[DONE]"), Line::Done);
        assert_eq!(parse_line("data: [DONE]"), Line::Done);
    }

    #[test]
    fn thinking_and_empty_deltas_are_not_shown() {
        for l in [
            r#"data: {"choices":[{"delta":{"reasoning_content":"hmm"}}]}"#,
            r#"data: {"choices":[{"delta":{"role":"assistant","content":""}}]}"#,
            r#"data: {"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
            ": keep-alive",
            "",
            "event: ping",
            "data: not json",
        ] {
            assert_eq!(parse_line(l), Line::Nothing, "{l}");
        }
    }

    #[test]
    fn an_error_event_is_an_error() {
        assert_eq!(
            parse_line(r#"data: {"error":{"message":"model not found"}}"#),
            Line::Failed("model not found".into())
        );
    }
}

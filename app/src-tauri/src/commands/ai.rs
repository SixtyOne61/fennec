//! AI commands: install and runtime of the `ai` module, semantic search,
//! explanations.

use super::{Core, Sessions, session};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{Emitter, State, WebviewWindow};

/// Install state of the `ai` module: each option ready or not, bytes to
/// download or freed, the download in progress. Updates come as
/// `ai-install` events.
#[tauri::command]
pub fn ai_install_status(core: Core) -> fennec_ai::InstallStatus {
    core.ai.status()
}

/// Downloads what the checked options miss (after a failure or a cancel,
/// or a new pinned version).
#[tauri::command]
pub fn ai_download(core: Core) {
    core.sync_ai(true);
}

/// Stops the download in progress; it resumes where it stopped next time.
#[tauri::command]
pub fn ai_cancel_download(core: Core) {
    core.ai.cancel();
}

/// What the local AI model is doing now (loaded in memory or not); later
/// changes come as `ai-runtime` events.
#[tauri::command]
pub fn ai_runtime_status(core: Core) -> crate::core::AiRuntimeEvent {
    core.ai_runtime_state()
}

/// Kills the `llama-server` processes started by Fennec, which gives back
/// their RAM and VRAM; the next request loads the model again.
#[tauri::command]
pub fn ai_stop_servers(core: Core) {
    core.stop_ai_servers();
}

/// Progress of the semantic search vectors of this window's project; `None`
/// when they are off (no index, or the `ai` option unchecked).
#[tauri::command]
pub fn semantic_status(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
) -> Option<fennec_ai::SemanticStatus> {
    session(&window, &core, &sessions)
        .semantic()
        .map(|p| p.status())
}

/// Semantic search in this window's project: the 50 closest chunks, best
/// first. Loads the embedding model if needed.
#[tauri::command]
pub async fn semantic_search(
    window: WebviewWindow,
    core: Core<'_>,
    sessions: State<'_, Sessions>,
    query: String,
) -> Result<Vec<fennec_ai::SemanticHit>, String> {
    let pipeline = session(&window, &core, &sessions)
        .semantic()
        .ok_or("semantic search is off")?;
    tauri::async_runtime::spawn_blocking(move || pipeline.search(&query))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// "Prepare semantic search": the first pass (or its resumption).
#[tauri::command]
pub fn semantic_prepare(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    if let Some(p) = session(&window, &core, &sessions).semantic() {
        p.prepare();
    }
}

/// "Rebuild semantic search": deletes the vectors and starts again.
#[tauri::command]
pub fn semantic_rebuild(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    if let Some(p) = session(&window, &core, &sessions).semantic() {
        p.rebuild();
    }
}

/// Stops the pass after the current batch; "Prepare" resumes it.
#[tauri::command]
pub fn semantic_cancel(window: WebviewWindow, core: Core, sessions: State<Sessions>) {
    if let Some(p) = session(&window, &core, &sessions).semantic() {
        p.cancel();
    }
}

/// What to explain, as the window sends it.
#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ExplainTarget {
    /// The definition at `line` of `file` (cursor or outline). `file`, here
    /// and below: relative to the project, or `Engine/...` for an engine
    /// header.
    Symbol {
        file: String,
        line: u32,
    },
    File {
        file: String,
    },
    /// An error or a log line, as text.
    Error {
        message: String,
    },
    /// The viewer's selection, as whole lines (from 1).
    #[serde(rename_all = "camelCase")]
    Selection {
        file: String,
        start_line: u32,
        end_line: u32,
    },
    /// A question about the project: answered from the chunks semantic
    /// search ranks best for it.
    Question {
        text: String,
    },
}

/// Event of an explanation, sent to the window that asked (`ai-explain`).
/// `id` is the one the window gave: events of an older request are ignored.
#[derive(Serialize, Clone)]
#[serde(tag = "event", rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum ExplainEvent {
    /// The context is built and the model is being asked.
    #[serde(rename_all = "camelCase")]
    Started {
        id: u64,
        kind: fennec_ai::explain::TargetKind,
        title: String,
        /// The context was cut to fit the budget.
        truncated: bool,
        /// Where cited `Engine/...` paths are (the folder that contains
        /// `Engine/`), while the engine headers are attached.
        engine_root: Option<PathBuf>,
    },
    /// A piece of the answer, in order.
    Token {
        id: u64,
        text: String,
    },
    Done {
        id: u64,
    },
    Cancelled {
        id: u64,
    },
    /// `code`: `explanationsOff` (the option is unchecked: offer the
    /// download), `notInstalled` (the model is not downloaded yet),
    /// `noContext` (nothing to explain there), `invalidEndpoint`, `failed`.
    Error {
        id: u64,
        #[cfg_attr(
            test,
            ts(
                type = r#""explanationsOff" | "notInstalled" | "noContext" | "invalidEndpoint" | "failed""#
            )
        )]
        code: &'static str,
        message: String,
    },
}

const EXPLAIN_EVENT: &str = "ai-explain";

/// Explains a symbol, a file, a selection or an error of this window's
/// project, or answers a question about it from semantic search (or of the engine headers attached to its index): answers
/// with `ai-explain` events, the answer streaming as `token` events. A
/// request cancels the one before it (one answer at a time, no history).
#[tauri::command]
pub fn explain(
    window: WebviewWindow,
    core: Core,
    sessions: State<Sessions>,
    id: u64,
    target: ExplainTarget,
    lang: String,
) {
    let session = session(&window, &core, &sessions);
    let core = core.inner().clone();
    let token = fennec_ai::explain::CancelToken::default();
    if let Some((_, previous)) = core
        .explanation
        .lock()
        .expect("explanation")
        .replace((id, token.clone()))
    {
        previous.cancel();
    }
    let spawned = std::thread::Builder::new()
        .name("fennec-explain".into())
        .spawn({
            let window = window.clone();
            move || {
                let send = |event: ExplainEvent| {
                    let _ = window.emit(EXPLAIN_EVENT, event);
                };
                session.explain(id, target, &lang, &token, &send);
                let mut current = core.explanation.lock().expect("explanation");
                if current.as_ref().is_some_and(|(i, _)| *i == id) {
                    *current = None;
                }
            }
        });
    if let Err(e) = spawned {
        let _ = window.emit(
            EXPLAIN_EVENT,
            ExplainEvent::Error {
                id,
                code: "failed",
                message: e.to_string(),
            },
        );
    }
}

/// Stops the explanation being generated, if any.
#[tauri::command]
pub fn explain_cancel(core: Core) {
    if let Some((_, token)) = core.explanation.lock().expect("explanation").as_ref() {
        token.cancel();
    }
}

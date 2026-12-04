//! Explanations (3b): the context of a symbol, a file, a selection, an
//! error or a question (from semantic search), the
//! prompts, and the streamed answer of the LLM (the pinned one in a
//! `llama-server` process, or a custom endpoint on this machine).

mod chat;
mod context;
mod endpoint;
mod project;
mod prompt;

pub use chat::{CancelToken, ChatError, Outcome, stream_chat};
pub use context::{
    CONTEXT_CHARS, CONTEXT_TOKENS, CodeSource, Context, ContextError, Passage, QUESTION_PASSAGES,
    Target, TargetKind, build,
};
pub use endpoint::{CustomEndpoint, EndpointError};
pub use project::ProjectCode;
pub use prompt::{ChatMessage, Lang, messages};

use crate::runtime::{ModelServer, RuntimeError};

/// Where answers come from.
#[derive(Clone)]
pub enum Backend {
    /// The pinned LLM, launched on demand.
    Local(ModelServer),
    /// An OpenAI-compatible server on this machine; Fennec launches and
    /// downloads nothing.
    Custom(CustomEndpoint),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExplainError {
    #[error(transparent)]
    Runtime(#[from] RuntimeError),
    #[error("the explanation failed: {0}")]
    Chat(String),
}

pub struct Explainer {
    http: reqwest::blocking::Client,
    backend: Backend,
}

impl Explainer {
    pub fn new(backend: Backend) -> Self {
        Self {
            http: crate::download::local_client().expect("HTTP client"),
            backend,
        }
    }

    /// Streams the explanation of `context` in `lang`: `on_token` gets each
    /// piece of text as it comes. A cancel ends it at once, with
    /// [`Outcome::Cancelled`].
    pub fn explain(
        &self,
        context: &Context,
        lang: Lang,
        cancel: &CancelToken,
        on_token: &mut dyn FnMut(&str),
    ) -> Result<Outcome, ExplainError> {
        let messages = messages(lang, context);
        match &self.backend {
            Backend::Custom(e) => stream_chat(
                &self.http,
                &e.base_url,
                None,
                e.model.as_deref(),
                &messages,
                cancel,
                on_token,
            )
            .map_err(|e| ExplainError::Chat(e.0)),
            Backend::Local(server) => {
                if cancel.is_cancelled() {
                    return Ok(Outcome::Cancelled);
                }
                let endpoint = server.ensure()?;
                // The idle unload waits for the stream.
                let _busy = server.request_guard();
                if cancel.is_cancelled() {
                    return Ok(Outcome::Cancelled);
                }
                stream_chat(
                    &self.http,
                    &format!("{}/v1", endpoint.base_url),
                    Some(&endpoint.api_key),
                    None,
                    &messages,
                    cancel,
                    on_token,
                )
                .map_err(|e| {
                    // A dropped connection is usually the process dying.
                    if server.is_running() {
                        ExplainError::Chat(e.0)
                    } else {
                        ExplainError::Runtime(RuntimeError::Exited(e.0))
                    }
                })
            }
        }
    }
}

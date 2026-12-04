//! AI part of a session: the semantic search pipeline (which waits while a
//! build or a Play / Run runs) and explanations. The explanation in flight
//! is the core's (one at a time for every window); the hand-off to an
//! external agent is `crate::handoff`.

use super::Session;
use crate::commands::{ExplainEvent, ExplainTarget};
use crate::events::UiEvent;
use fennec_ai::EmbeddingPipeline;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Default)]
pub(super) struct AiPart {
    state: Mutex<AiState>,
}

#[derive(Default)]
struct AiState {
    /// Semantic search vectors, while the index and the `ai` module with
    /// its semantic search option are on.
    semantic: Option<Arc<EmbeddingPipeline>>,
    /// A build / a Play or Run started by Fennec is running: embedding
    /// waits (it would compete for the GPU and the CPU).
    building: bool,
    playing: bool,
}

impl AiState {
    fn paused(&self) -> bool {
        self.building || self.playing
    }
}

impl AiPart {
    fn st(&self) -> MutexGuard<'_, AiState> {
        self.state.lock().expect("ai state")
    }

    /// A build or a run started or ended (`None`: unchanged).
    pub(super) fn set_busy(&self, building: Option<bool>, playing: Option<bool>) {
        let mut s = self.st();
        if let Some(b) = building {
            s.building = b;
        }
        if let Some(p) = playing {
            s.playing = p;
        }
        if let Some(semantic) = &s.semantic {
            semantic.set_paused(s.paused());
        }
    }

    #[cfg(test)]
    fn paused(&self) -> bool {
        self.st().paused()
    }
}

impl Session {
    /// Starts or stops the semantic search pipeline to match the `ai`
    /// module, its semantic search option and the index. Started, it only
    /// updates a store prepared before; the first pass waits for "Prepare".
    pub fn sync_semantic(&self) {
        let wanted = self
            .core
            .ai_wanted()
            .features
            .contains(&fennec_ai::Feature::SemanticSearch);
        let (files, index) = (self.project_files(), self.index());
        let current = self.semantic().is_some();
        match (wanted, files, index, current) {
            (true, Some(files), Some(index), false) => {
                let store = fennec_ai::vectors::vectors_path(self.core.ai.dir(), files.root());
                let bus = self.bus.clone();
                let core = Arc::downgrade(&self.core);
                let started = EmbeddingPipeline::for_project(
                    files.clone(),
                    index,
                    Arc::new(self.core.ai_embeddings.clone()),
                    &store,
                    move |status| {
                        bus.send(UiEvent::SemanticStatus {
                            status: Some(status.clone()),
                        });
                    },
                    // The model was deleted or never downloaded: download it
                    // (the status bar shows the progress); the pass resumes.
                    move || {
                        if let Some(core) = core.upgrade() {
                            core.sync_ai(true);
                        }
                    },
                );
                match started {
                    Ok(pipeline) => {
                        let status = pipeline.status();
                        {
                            let mut s = self.ai.st();
                            pipeline.set_paused(s.paused());
                            s.semantic = Some(Arc::new(pipeline));
                        }
                        self.bus.send(UiEvent::SemanticStatus {
                            status: Some(status),
                        });
                    }
                    Err(e) => log::warn!(
                        "{}: semantic search unavailable: {e}",
                        files.root().display()
                    ),
                }
            }
            (true, Some(_), Some(_), true) => {}
            (_, _, _, true) => {
                self.ai.st().semantic = None;
                self.bus.send(UiEvent::SemanticStatus { status: None });
            }
            _ => {}
        }
    }

    /// The semantic search pipeline, while it is on.
    pub fn semantic(&self) -> Option<Arc<EmbeddingPipeline>> {
        self.ai.st().semantic.clone()
    }

    /// Drops the semantic pipeline; nothing runs any more.
    pub(super) fn ai_close(&self) {
        let had_semantic = {
            let mut s = self.ai.st();
            s.building = false;
            s.playing = false;
            s.semantic.take().is_some()
        };
        if had_semantic {
            self.bus.send(UiEvent::SemanticStatus { status: None });
        }
    }

    /// Explains `target` (or answers a question from semantic search),
    /// sending its events through `send`. Blocking: run it on its own thread.
    pub fn explain(
        &self,
        id: u64,
        target: ExplainTarget,
        lang: &str,
        token: &fennec_ai::explain::CancelToken,
        send: &dyn Fn(ExplainEvent),
    ) {
        use fennec_ai::explain::{
            Backend, ExplainError, Explainer, Lang, Outcome, ProjectCode, Target,
        };
        let core = &self.core;
        let fail =
            |code: &'static str, message: String| send(ExplainEvent::Error { id, code, message });
        let options = core.ai_options();
        let module_on = core
            .registry
            .lock()
            .expect("registry")
            .is_enabled(fennec_ai::MODULE_ID);
        if !module_on || !options.explanations {
            return fail("explanationsOff", "explanations are off".into());
        }
        let backend = if options.custom_endpoint.is_empty() {
            Backend::Local(core.ai_llm.clone())
        } else {
            match fennec_ai::explain::CustomEndpoint::parse(
                &options.custom_endpoint,
                &options.custom_endpoint_model,
            ) {
                Ok(e) => Backend::Custom(e),
                Err(e) => return fail("invalidEndpoint", e.to_string()),
            }
        };
        let (Some(files), Some(index)) = (self.project_files(), self.index()) else {
            return fail("noContext", "the project is not indexed".into());
        };
        let target = match target {
            ExplainTarget::Symbol { file, line } => Target::Symbol { file, line },
            ExplainTarget::File { file } => Target::File { file },
            ExplainTarget::Error { message } => Target::Error { message },
            ExplainTarget::Selection {
                file,
                start_line,
                end_line,
            } => Target::Selection {
                file,
                start_line,
                end_line,
            },
            ExplainTarget::Question { text } => {
                let Some(semantic) = self.semantic() else {
                    return fail("noContext", "semantic search is off".into());
                };
                let hits = match semantic.search(&text) {
                    Ok(hits) => hits,
                    Err(e) => return fail("failed", e.to_string()),
                };
                if hits.is_empty() {
                    return fail(
                        "noContext",
                        "semantic search found nothing for this question".into(),
                    );
                }
                if token.is_cancelled() {
                    return send(ExplainEvent::Cancelled { id });
                }
                let passages = hits
                    .iter()
                    .take(fennec_ai::explain::QUESTION_PASSAGES)
                    .map(fennec_ai::explain::Passage::from)
                    .collect();
                Target::Question { text, passages }
            }
        };
        let engine_root = index.engine().map(|e| e.root().to_path_buf());
        let context = match fennec_ai::explain::build(&ProjectCode::new(files, index), &target) {
            Ok(c) => c,
            Err(e) => return fail("noContext", e.to_string()),
        };
        send(ExplainEvent::Started {
            id,
            kind: context.kind,
            title: context.title.clone(),
            truncated: context.truncated,
            engine_root,
        });
        let explainer = Explainer::new(backend);
        let result = explainer.explain(&context, Lang::from_tag(lang), token, &mut |text| {
            send(ExplainEvent::Token {
                id,
                text: text.to_string(),
            });
        });
        match result {
            Ok(Outcome::Finished) => send(ExplainEvent::Done { id }),
            Ok(Outcome::Cancelled) => send(ExplainEvent::Cancelled { id }),
            Err(ExplainError::Runtime(fennec_ai::RuntimeError::NotInstalled)) => {
                fail(
                    "notInstalled",
                    "the explanation model is not downloaded".into(),
                );
            }
            // Stopped on purpose (the option was unchecked, or "Stop" in the status bar).
            Err(ExplainError::Runtime(fennec_ai::RuntimeError::Stopped)) => {
                send(ExplainEvent::Cancelled { id })
            }
            Err(e) => fail("failed", e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedding_waits_while_a_build_or_a_run_is_going() {
        let ai = AiPart::default();
        assert!(!ai.paused());
        ai.set_busy(Some(true), None);
        assert!(ai.paused());
        ai.set_busy(None, Some(true));
        ai.set_busy(Some(false), None);
        // The game still runs.
        assert!(ai.paused());
        ai.set_busy(None, Some(false));
        assert!(!ai.paused());
    }
}

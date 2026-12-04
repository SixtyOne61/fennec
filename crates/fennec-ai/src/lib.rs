//! Local AI behind the `ai` module (Phase 3): semantic search over the
//! symbol index, then explanations. Inference runs in `llama-server` child
//! processes on `127.0.0.1` only
//! ([ADR-0008](../../docs/adr/0008-local-llama-server-process.md)); vectors
//! are int8 in a SQLite file per project
//! ([ADR-0009](../../docs/adr/0009-int8-vectors-in-sqlite.md)). No Tauri here.
//!
//! Disabled, the module holds nothing: no thread, no process, no file.
//! Its only network access is the download of the pinned assets, after the
//! user checked an option.

pub mod assets;
pub mod chunks;
mod download;
pub mod explain;
mod install;
mod layout;
mod module;
pub mod pipeline;
mod runtime;
#[cfg(test)]
mod test_server;
pub mod vectors;

pub use assets::{ASSETS, Asset, AssetKind, EMBEDDING_MODEL, Feature, LLAMA_SERVER, LLM_MODEL};
pub use download::DownloadError;
pub use install::{FeatureStatus, InstallStatus, Installer, Progress, Wanted, cleanup};
pub use layout::AiDir;
pub use module::{AiModule, AiOptions, MODULE_ID, options_from, settings};
pub use pipeline::{EmbeddingPipeline, SearchError, SemanticHit, SemanticState, SemanticStatus};
pub use runtime::{
    Endpoint, ModelServer, RequestGuard, Role, RuntimeError, ServerEvent, ServerOptions,
    ServerState, clear_stale_keys, is_notable, server_args,
};

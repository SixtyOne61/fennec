//! Local AI behind the `ai` module (Phase 3): semantic search over the
//! symbol index, then explanations. Inference runs in `llama-server` child
//! processes on `127.0.0.1` only
//! ([ADR-0008](../../docs/adr/0008-local-llama-server-process.md)); vectors
//! are int8 in a SQLite file per project
//! ([ADR-0009](../../docs/adr/0009-int8-vectors-in-sqlite.md)). No Tauri here.
//!
//! Disabled, the module holds nothing: no thread, no process, no file.

mod module;

pub use module::{AiModule, AiOptions, MODULE_ID, options_from, settings};

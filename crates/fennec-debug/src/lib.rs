//! Module `debug` (ADR-0012): native debugging of Unreal C++ code.
//!
//! - [`dap`]: Debug Adapter Protocol framing (`Content-Length` headers, JSON
//!   bodies) and the messages the host sends.
//! - [`host`] (Windows only): `fennec.exe debug-host`, the process that runs
//!   DbgEng (`dbgeng.dll`, part of Windows) during a debug session and speaks
//!   DAP on stdin/stdout. Fennec itself never loads DbgEng.
//! - [`paths`], [`launch`], [`exceptions`]: the pure parts of the host
//!   (source path matching, command line and environment block, exception
//!   names), tested on their own.
//! - Fennec's side: [`module`] (manifest and settings), [`client`] (a DAP
//!   client), [`adapter`] (the host started through `fennec-runner`),
//!   [`session`] (phases of a session, host events), [`breakpoints`] and
//!   [`location`] (the file and line to show at a stop), [`stack`] (the
//!   call stack as the Debug panel shows it), [`values`] (the locals:
//!   values cut, unreadable ones named, pages, `.natvis` files to load),
//!   [`attach`] (the processes to attach to, a denied attach).
//!   The session itself lives in the app (`session/debug.rs`).

pub mod adapter;
pub mod attach;
pub mod breakpoints;
pub mod client;
pub mod dap;
pub mod exceptions;
pub mod launch;
pub mod location;
pub mod module;
pub mod paths;
pub mod session;
pub mod stack;
pub mod values;

pub use module::{DebugModule, DebugOptions, MODULE_ID, options_from, settings};

#[cfg(windows)]
pub mod host;

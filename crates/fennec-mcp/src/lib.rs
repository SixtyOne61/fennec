//! Read-only MCP server for external agents (ADR-0010).
//!
//! `fennec.exe mcp` runs [`run_stdio`]: an MCP server over stdin/stdout
//! ([`protocol`]) that forwards each tool call over a named pipe ([`pipe`])
//! to the running Fennec, which answers it with [`tools::execute`] against
//! its open windows. The pipe exists only while the setting "Allow external
//! agents (MCP)" is on; otherwise every tool answers with an error text.

pub mod editor_log;
pub mod output;
pub mod pipe;
pub mod protocol;
pub mod tools;

pub use output::OutputRing;
pub use pipe::{PipeCaller, PipeServer, pipe_name};
pub use protocol::{ToolCaller, ToolOutcome, serve};
pub use tools::{Workspace, execute};

/// The `fennec mcp` subcommand: serves MCP on stdin/stdout until stdin
/// closes. Returns the process exit code.
pub fn run_stdio() -> i32 {
    let caller = PipeCaller::new(pipe_name());
    let stdin = std::io::stdin().lock();
    let stdout = std::io::stdout().lock();
    match serve(stdin, stdout, &caller) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("fennec mcp: {e}");
            1
        }
    }
}

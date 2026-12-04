// Release builds are GUI apps: no console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `fennec mcp`: the MCP server for external agents, no window.
    if let Some(code) = fennec_app_lib::mcp::run_from_args() {
        std::process::exit(code);
    }
    fennec_app_lib::run();
}

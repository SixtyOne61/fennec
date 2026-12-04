# Read-only MCP server (`fennec mcp`)

Status: done
Type: task

Audit §2, opening 1. The author debugs by talking with an external agent (Claude Code or another). Fennec knows what that agent does not see: the live editor log, deduplicated problems, the build output, the symbol index, semantic search. An MCP server lets the agent ask Fennec; nothing is added inside Fennec's UI and Fennec does not depend on the agent.

## Design

- `fennec.exe mcp` runs a stdio MCP server (JSON-RPC 2.0, protocol version as current MCP spec: `initialize`, `tools/list`, `tools/call`, `ping`, notifications ignored). It must branch **before** the Tauri builder and the single-instance plugin, open no window, and work although the release exe uses the GUI subsystem (inherited redirected handles; verify with a spawned child in a test).
- It talks to the running Fennec over a local named pipe (`\\.\pipe\fennec-mcp-<user SID or name hash>`, current user only), served by the app only while the setting "Allow external agents (MCP)" (General, default **off**) is on. Fennec not running or the setting off: tools answer with a clear error text, the server does not crash.
- Hand-written protocol code with `serde_json` (no heavy SDK); keep the dependency list unchanged if possible.
- Tools, read-only:
  - `list_projects`: open windows with project name, root, kind, editor running.
  - `problems(project?, source?, min_severity?)`: deduplicated problems with file, line, count, message, details.
  - `editor_log(project?, tail=200, min_level?, category?, contains?)`: read from the editor log file on disk (`Saved/Logs/<Project>.log`), parsed with the existing parser.
  - `build_output(project?, tail=200)`: needs a backend ring buffer of the last build/run lines (e.g. 5,000 lines per pane), allocated only while the MCP setting is on.
  - `find_definition(name, project?)`, `who_includes(file, project?)`, `outline(file, project?)`: from the symbol index.
  - `semantic_search(query, project?)`: only when the project is prepared; the model loads as for the Search view.
  - `project` defaults to the only open project, else an error listing them.
- Results are text (Markdown) with `path:line` locations, capped in size (e.g. 20k characters) with a note when cut.
- Settings help text explains how to register it, e.g. `claude mcp add fennec -- "C:\...\fennec.exe" mcp`; README gets a short section.

## Acceptance

- The design above, with tests: protocol framing and dispatch (unit), each tool against a fake app state, pipe refused when the setting is off, `fennec mcp` with no Fennec running.
- A new ADR (`docs/adr/0010-mcp-server.md`): why a separate stdio process plus a pipe, read-only first, off by default, no agent embedded.
- `docs/architecture.md` updated. Actions (`build`, `live_coding`) are out of scope (later, behind their own setting).

## Answer

Done on 2026-12-04.

- New crate `crates/fennec-mcp` (only `serde_json`, `fennec-diagnostics` and `windows-sys`, already in the workspace): `protocol.rs` (hand-written JSON-RPC 2.0, one message per line: `initialize` with version negotiation among 2025-11-25, 2025-06-18, 2025-03-26, 2024-11-05, `ping`, `tools/list`, `tools/call`; notifications and responses ignored, old-style batches answered; tool errors are `isError` results), `tools.rs` (the eight read-only tools with JSON schemas and `readOnlyHint`, the `Workspace` trait they read, project defaulting, Markdown with `path:line`, 20,000-character cap with a note; log and output tails keep the most recent lines that fit), `editor_log.rs` (last 16 MB of `Saved/Logs/<Project>.log`, `UnrealLogParser`, filters `min_level`, `category`, `contains`), `output.rs` (`OutputRing`, 5,000 lines), `pipe.rs` (named pipe `\.\pipe\fennec-mcp-<FNV hash of the user SID>`, `FENNEC_MCP_PIPE` overrides it for tests; DACL for the current user SID only, `PIPE_REJECT_REMOTE_CLIENTS`, `FILE_FLAG_FIRST_PIPE_INSTANCE`, client opens with `SECURITY_IDENTIFICATION` and checks that the server process has the same user SID; one thread per connection, each `fennec mcp` call opens the pipe anew).
- `main.rs` branches on `fennec mcp` (exactly that argument) before `run()`, so before the Tauri builder and the single-instance plugin. Nothing else is touched in that process.
- `app/src-tauri/src/mcp.rs`: `sync` starts or drops the `PipeServer` from the `general.mcp` setting (at setup and when `save_settings` changes it); `AppWorkspace` answers from the open windows (problem store, `UnrealProject::log_file` / `editor_running`, index definitions / includes / outline, semantic pipeline, which must be prepared and loads its model like the Search view); `OutputTap` on each window's `EventBus` records build and run lines only while the pipe is served and frees them when it stops; `mcp_info` command for the Settings help.
- Setting `general.mcp` (default off) in `fennec-settings`; Settings > General checkbox "Allow external agents (MCP)" with help text and the `claude mcp add fennec -- "<exe>" mcp` line for this exe, plus the error if the pipe could not be served (en, fr).
- README section "For your coding agent", ADR-0010, `docs/architecture.md` (crate list and a "MCP server" key idea).
- Tests: protocol framing and dispatch (7), tools against a fake workspace (11, every tool, project defaulting, cap), editor log reader (3), ring (1), pipe round trip / several clients / stopped server refused / name taken / bad request (6), settings default (1), app: the pipe follows the setting (off refuses with the "not reachable" text) and the output tap (2), and `tests/mcp_cli.rs` spawning `fennec mcp` with piped stdin/stdout and no Fennec serving: initialize, notification, ping, tools/list, a tool call answering the error text, clean exit. It also passes with `cargo test --release` (GUI-subsystem exe, inherited redirected handles); CI runs it in debug only.
- Left: actions (`build`, `live_coding`) are out of scope. Errors when the pipe cannot be served go to `eprintln!` (this branch predates the file logger of ticket 01; switch to `log::warn!` on merge).

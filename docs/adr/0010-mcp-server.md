# ADR-0010: External agents read Fennec through a stdio MCP process and a user-only pipe

Status: accepted (2026-12-04)

## Context

The author debugs by talking with an external agent (Claude Code or another). Fennec knows what that agent does not see: the live Unreal editor log, deduplicated problems, the last build output, the symbol index and semantic search. Fennec embeds no agent and must not depend on one ([ADR-0008](0008-local-llama-server-process.md) keeps its own AI local and small). MCP clients start servers as child processes speaking JSON-RPC over stdin/stdout; the data lives in the running Fennec windows. Options were: an HTTP/SSE MCP endpoint inside the app, a stdio server that reads the files on disk by itself, or a stdio server that asks the running app.

## Decision

- **`fennec.exe mcp` is a separate stdio process.** `main` checks the arguments before the Tauri builder and the single-instance plugin, so it opens no window and never talks to a running Fennec as a second instance. The release exe uses the GUI subsystem; the agent passes redirected handles, which the process inherits, so stdin/stdout work anyway.
- **It forwards each tool call over a local named pipe** to the running app: `\\.\pipe\fennec-mcp-<hash of the user SID>`, one JSON line per request and per answer. The pipe's DACL grants access to the current user's SID only, remote clients are rejected, the first instance is created with `FILE_FLAG_FIRST_PIPE_INSTANCE` (the app does not serve a name someone else holds), the client connects with `SECURITY_IDENTIFICATION` and checks that the serving process belongs to the same user.
- **Off by default.** The pipe exists only while Settings > General > "Allow external agents (MCP)" is on; turning it off drops the server at once. Fennec not running or the setting off: every tool answers an error text (`isError`), the MCP process keeps running.
- **Read-only first.** Eight tools: `list_projects`, `problems`, `editor_log`, `build_output`, `find_definition`, `who_includes`, `outline`, `semantic_search`, all annotated `readOnlyHint`. Actions (`build`, `live_coding`) are out of scope; they will come later behind their own setting.
- **No agent embedded.** Fennec never starts, calls or shows an agent here: the agent asks, Fennec answers.
- **Hand-written protocol** on `serde_json` (crate `fennec-mcp`): `initialize` with version negotiation, `ping`, `tools/list`, `tools/call`, notifications ignored. No MCP SDK, no async runtime, no new dependency.
- Answers are Markdown with `path:line` locations, capped at 20,000 characters with a note when cut. `editor_log` reads the log file on disk (its last 16 MB) with the existing parser; `build_output` reads per-window ring buffers (5,000 lines per pane), allocated only while the setting is on and freed when it goes off.

## Consequences

- The agent's process lives and dies with the agent; Fennec can start, stop or change the setting while it runs (each call opens the pipe anew).
- No TCP port is opened: no web page or other user can reach the data, and nothing is listening at all by default.
- The tools see exactly what the windows see (same problem store, same index, same semantic pipeline, which loads its model on demand as the Search view does), without a second copy of the state.
- A tool call holds a thread of the app while it runs (one thread per connection); calls are short and read-only.
- Named pipes are Windows-only, like Fennec today; another OS would need a Unix socket with the same rules.

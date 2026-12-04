# Read-only MCP server (`fennec mcp`)

Status: ready-for-agent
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

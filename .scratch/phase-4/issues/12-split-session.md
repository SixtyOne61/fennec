# Split `Session` and `commands.rs` by domain

Status: ready-for-agent
Type: task
Blocked by: 01, 02, 03, 04, 05, 07, 08, 09, 10, 11

Audit §4. `app/src-tauri/src/session.rs` (about 1,500 lines) holds one `Mutex<State>` of about 20 fields for build/run, files, index, semantic search and pickers; `commands.rs` (about 1,200 lines) holds every command. The editor monitor, IPC calls and callbacks all take the same lock.

## Acceptance

- `Session` becomes a thin owner of parts, each with its own lock and file: build/run/editor (processes, tails, monitor, problems), navigation (files, index, engine, pickers), AI (semantic pipeline, explanations, hand-off), Unreal tools. Cross-part calls go through small methods (e.g. build start pauses index and AI) instead of reaching into another part's state.
- `commands.rs` split into a folder by the same domains; command names and payloads unchanged (no frontend change).
- No behaviour change. Lock ordering documented at the top of `session/mod.rs`; no part holds its lock while calling another part.
- All existing tests pass unchanged; add tests for the cross-part calls that were implicit (build start pauses index and semantic pipeline and unloads models, project close stops everything).

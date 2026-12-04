# Split `Session` and `commands.rs` by domain

Status: done
Type: task
Blocked by: 01, 02, 03, 04, 05, 07, 08, 09, 10, 11

Audit §4. `app/src-tauri/src/session.rs` (about 1,500 lines) holds one `Mutex<State>` of about 20 fields for build/run, files, index, semantic search and pickers; `commands.rs` (about 1,200 lines) holds every command. The editor monitor, IPC calls and callbacks all take the same lock.

## Acceptance

- `Session` becomes a thin owner of parts, each with its own lock and file: build/run/editor (processes, tails, monitor, problems), navigation (files, index, engine, pickers), AI (semantic pipeline, explanations, hand-off), Unreal tools. Cross-part calls go through small methods (e.g. build start pauses index and AI) instead of reaching into another part's state.
- `commands.rs` split into a folder by the same domains; command names and payloads unchanged (no frontend change).
- No behaviour change. Lock ordering documented at the top of `session/mod.rs`; no part holds its lock while calling another part.
- All existing tests pass unchanged; add tests for the cross-part calls that were implicit (build start pauses index and semantic pipeline and unloads models, project close stops everything).

## Answer

Done on 2026-12-04.

- `app/src-tauri/src/session/`: `mod.rs` keeps `Session` (label, bus, core, searches), the open project behind its own `opened` lock (project, plain root, selection, run mode, launch arguments), open / open plain / shutdown and the project state. Parts, each a struct with private state behind its own `Mutex`:
  - `build.rs` `BuildPart`: build and run handles, log tails, monitor, pending Play, alerted sources, the `ProblemStore` (its own lock), the editor-running flag;
  - `navigation.rs` `NavigationPart`: files, watcher forwarding, recent files, the index and the engine index table, Ctrl+P / Ctrl+T pickers;
  - `ai.rs` `AiPart`: semantic pipeline and the building / playing flags; `Session::explain` (moved from `commands.rs`); the explanation in flight stays in `AppCore` (one for every window, as before);
  - `unreal.rs`: Unreal tools, no state, asks the build part (`own_run_pid`, `build_running`).
  The state fields are private to each part's module, so another part cannot reach into them: it calls methods.
- Cross-part effects go through the `Parts` trait (pause index, AI busy, unload models, cancel search, remove hand-off files, close build / AI / navigation) and three rules: `build_changed`, `run_changed`, `close`. `Session` implements `Parts`; the old `set_busy` / `pause_index` / `shutdown` bodies became these.
- Locks documented at the top of `session/mod.rs`: every session lock is a leaf (taken, used, released before calling anything else); the one nesting is the AI part pausing its own pipeline. Two places that held the old lock while calling out no longer do: `open` created `ProjectFiles` (core `settings` lock) under it, and `shutdown` closed the files under it.
- `commands/`: `mod.rs` (`Sessions`, `session` helper, `focus`), `app.rs` (bootstrap, open / close, settings, modules, recent, context menu, external editor, Explorer, logs), `build.rs`, `navigation.rs`, `ai.rs`, `unreal.rs`, re-exported with `pub use` so `lib.rs`, `handoff.rs` and `mcp.rs` are unchanged. Command names and payloads unchanged; frontend untouched (one comment in `ipc.ts`).
- Tests: existing ones pass unchanged (moved with their code; the monitor interval test now also runs off Windows). New: build start unloads models, pauses the index and the semantic pipeline; build end resumes without touching the models; a run pauses the pipeline and unloads the models but not the index; close cancels search, removes hand-off files, stops the build part, then AI before navigation; `AiPart` stays paused while either a build or a run goes.
- Not done or not verified: the cross-part tests run against a fake `Parts`, not a real `Session`, because `AppCore::new` uses the user's real AI folder (it would delete downloaded models). No manual run in the app. One event order changed on close: `semanticStatus null` now goes before `indexStatus null` (the frontend handles them independently).

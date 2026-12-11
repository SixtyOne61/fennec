# Debug action for Unreal, engine symbols notice

Status: done
Type: task
Blocked by: 02

## Acceptance

- New action `debug` (button next to Play, palette, shortcut `Alt+F5` by default, configurable): build like Play, then start the editor under the debug host with the `CommandSpec` the Unreal provider gives for Play (same args, so Python remote execution is enabled as usual, same env, cwd). The log tail, Problems, Live Coding and the editor monitor work as for Play.
- Shown only when the `debug` module is on and the project is Unreal. Disabled while a build, Play or debug session runs.
- Configuration hint: when the selected configuration is `Development` (editor), a one-line hint "Variables of your code may be optimized away: DebugGame Editor is better for debugging" with a button to switch; never blocks.
- Stop (Shift+F5) ends the session and kills the editor (as Play does).
- While the editor is paused in the debugger, the editor monitor and remote execution must not report it as stopped or hung, and must not time out into an error toast (they skip their checks while the session is `paused`).
- Engine symbols: before launch, check for PDB files of the engine (`Engine/Binaries/Win64/UnrealEditor-Core.pdb`). Missing: start anyway, and show a notice once per session: what works (your code), what does not (engine frames without names, no stepping into the engine), and how to get them: launcher installs: "Epic Games Launcher > Library > ▾ next to the engine version > Options > Editor symbols for debugging > Apply"; source or custom installed builds: the build has no symbols, rebuild it with them. "Don't show again for this engine" stored per engine build.
- Tests: command built from the Play spec, symbols check per engine kind (launcher, source, custom), hint shown for Development only.

## Comments

## Answer

Done. Described in `docs/architecture.md` ("Debug action"); no new ADR (the decisions are ADR-0012's).

- **Action** `debug` (Alt+F5 by default, configurable; palette; "Debug" button with a bug icon beside Play, shown only with the module on in an Unreal project, disabled while launching / a build / Play / a session runs; Stop takes Play's place during a session). Backend `debug_play` (`session/build.rs`): refused with a notice (`notice.debugBusy`) when something runs, and with `notice.debugEditorRunning` (+ Focus editor) when the project's editor is already open (attach is ticket 08). Builds the editor target like Play through the shared `build_then`; the pending launch is now `Pending::{Run(mode), Debug}`; a failed build gives `notice.debugCancelled`.
- **Launch** `debug_launch` (`session/debug.rs`): `run_spec(RunMode::Editor)` (the provider's Play command + the launch arguments, shared with `run`), `follow_run_log` (extracted from `run`: editor tail → Editor pane, Problems, Live Coding), then `debug_start(launch_target(spec))` (program, args, env, cwd copied as is, so remote execution stays enabled).
- A launched session counts as a Play: `run_changed(true/false)` at start/end (semantic pipeline waits, models unloaded); the editor monitor treats it as Fennec's own (`external: false`); the `process` event's pid is kept (`debug_pid`) and used by `editor_pid` (focus editor, Play while debugging brings it to the front).
- **Stop** (`stop`, Shift+F5) also calls `debug_stop`.
- **Paused**: the editor monitor skips its iteration (last state stands, no Live Coding timeout check); `live_coding` and `open_asset` return at once with an info notice `notice.editorPausedInDebugger` instead of waiting for remote execution's timeout; `editor_pid` does not ask remote execution.
- **Configuration hint**: with `Development` selected (and `DebugGame` available), Debug shows an info toast "Variables of your code may be optimized away: DebugGame Editor is better for debugging" with "Switch to DebugGame" (sets and saves the selection); the session starts anyway.
- **Engine symbols**: `fennec_unreal::engine`: `EngineKind {Launcher, Source, CustomInstalled}` (`installed_build` + `.egstore` folder or a version association → launcher), `has_symbols` (`Engine/Binaries/Win64/UnrealEditor-Core.pdb`), `build_key` (`root@version`). Missing: event `debugSymbolsMissing {engine, kind}` once per project (reset when the project closes), sticky info toast: what works / what not / how to get them (launcher path, or "built without symbols" for source and custom builds), button "Don't show again for this engine" → `debug_symbols_notice_off` stores the key in the module's new hidden setting `symbols_notice_off` (one key per line; `fennec_debug::module::{symbols_notice_off, with_symbols_notice_off}`).
- IPC: commands `debug_play`, `debug_symbols_notice_off`; `DebugEngineKind` binding; `UiEvent::DebugSymbolsMissing`. en/fr strings.
- **Tests**: Rust — the debug target is exactly Play's command (DebugGame exe, uproject first, remote execution args, user launch args, cwd, env); symbols notice per engine kind (launcher, source, custom), with symbols, turned off for a build; engine kind detection and `has_symbols`; the off list per engine build. Vitest — hint for Development only, notice text per kind, reducer ignores the notice event. All checks of the definition of done pass (fmt, clippy `-D warnings`, `cargo test --workspace`, `npm run check`, `npm test`, `npm run build`; `debug.svelte` stays its own chunk).

Left / for later tickets:
- Not checked by hand with a real editor (ticket 10): the toolbar button look, the symbols notice on a launcher install without symbols, the monitor while paused.
- The hint toast appears when Debug is clicked (the build has started with Development); switching applies to the next Debug.
- A non-zero exit of the debugged editor is not added to Problems as Play does ("The editor exited unexpectedly"): a crash pauses in the debugger instead (ticket 05 handles exceptions).
- Continue with F5 while paused, stepping keys: ticket 05.

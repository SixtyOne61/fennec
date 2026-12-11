# Execution control and the stop location

Status: done
Type: task
Blocked by: 03, 04

## Acceptance

- Debug toolbar while a session runs: Continue, Pause, Step over, Step into, Step out, Stop (or Detach, ticket 08). Shortcuts (configurable): Continue `F5` **only while paused** (otherwise F5 stays Play), Pause `Ctrl+Alt+Pause`, Step over `F10`, Step into `F11`, Step out `Shift+F11`. Buttons disabled when they do not apply.
- On a stop: Fennec's window comes to the front (setting of the app, like the error notification), the viewer opens the file of the top frame that has source (project first, then engine) at the line, the line is highlighted until the target runs again, and the Debug panel opens.
- Stop reasons shown in the panel header: breakpoint, step, pause, "Unreal ensure / check (debug break)", exception with code and name for common codes (access violation, stack overflow...). With `stop_on_ensure` off, ensures do not stop.
- The status bar shows the session state (running / paused at `file:line`).
- Tests: shortcut routing depends on the session state (F5 Play vs Continue), stop location choice (first frame with source), vitest for toolbar state.

## Comments

## Answer

Done. Described in `docs/architecture.md` ("Execution control and the stop location"); GLOSSARY gets "Stop location". No new ADR.

- **Controls**: commands `debug_continue`, `debug_pause`, `debug_step(kind)` (`DebugStepKind` over / into / out → `next` / `stepIn` / `stepOut`, with the stopped thread), sent from a thread of their own and only in the phase they apply to (else ignored). Actions `debug_continue` (F5), `debug_pause` (Ctrl+Alt+Pause), `debug_step_over` (F10), `debug_step_into` (F11), `debug_step_out` (Shift+F11), configurable, in the palette with `enabled` by phase. Toolbar: `modules/debug/DebugControls.svelte` beside Stop while a session exists (Continue, or Pause while running; the three steps), loaded with `import()` only then; Stop is disabled while ending. Detach is ticket 08.
- **F5 routing**: `keys.ts` `actionsFor` (every action of a key) + `pickAction(candidates, phase)`: the session's keys win while they apply and give way otherwise, so F5 is Continue only while paused, Play otherwise. The settings test still forbids two default actions on one key, except `debug_continue` = `play`. The Pause key is now named (`Pause`; Ctrl+Pause reports `Cancel` on that code).
- **Stop location**: at `stopped`, the phase changes at once, then `stackTrace` (top 32 frames) on a thread; `debugStopped` now carries `location {path, line, frame}`: the first frame from the top whose source is on this machine (`fennec_debug::location`: the PDB path as is, else rebased on the project root from its folder name, else on the engine root from `Engine`, every occurrence tried since `Bastion/Source/Bastion` and `Engine/Source/Runtime/Engine` repeat). A stop counter drops a stop whose debuggee went on meanwhile (backend and reducer).
- **On a stop**: the window comes to the front (new `notifications.focus_on_debug_stop`, on by default, checkbox in Settings > Notifications while the module is on; `core::focus_window`). The viewer opens the file at the line (`revealLine`: back/forward history only when the file changes, so stepping does not fill it), the line is highlighted (line decoration in the viewer's module slot, now installed for every file while the module is on, the gutter still only for breakpoint files) until the phase leaves `paused`, and the Debug tab shows.
- **Panel header** (`modules/debug/DebugHeader.svelte`, above the Debug console): state, reason (breakpoint, step, pause, "Unreal ensure / check (debug break)", "Exception: Access violation (0xC0000005)" with the host's names for common codes), clickable `path:line`, or "no source". **Status bar** (`modules/debug/DebugStatusItem.svelte`): debugging / paused at `File.cpp:42` (click shows it), replacing the generic state during a session.
- **`stop_on_ensure`**: passed as `stopOnEnsure` in `launch` / `attach`; off, the host goes on after an ensure's debug break with an `output` line. `exceptions::is_ensure_break` tells an ensure by its top frames: a lambda's `operator()` called by `DispatchCheckVerify` (UE 5) or by the function that defines it; `check` / `checkf` break in the function itself and still stop.
- **Tests**: Rust — ensure vs check frames, local source paths (as is, project moved, launcher engine, repeated `Engine`, CRT absent, `..` refused), first frame with a source, step kinds, `launch`/`attach` carry `stopOnEnsure`, default keys; host integration: the fixture's `__debugbreak` still stops with `stopOnEnsure: false`. Vitest — F5 Play vs Continue by phase and other session keys, toolbar state by phase, stop reasons, status label, a late stop dropped. All checks of the definition of done pass (fmt, clippy `-D warnings`, `cargo test --workspace`, `npm run check`, `npm test`, `npm run build`; the three components are their own chunks). One full `cargo test --workspace` run failed in `fennec-ai`'s `the_llm_is_launched_with_its_flags_and_streams_its_answer` (untouched, passes alone and in the next full run).

Left / for later tickets:
- Not checked by hand in the running app with an editor (ticket 10): the toolbar look, the focus on stop (Windows may only flash the taskbar if it refuses the foreground), the highlight, the ensure detection on a real UE 5 ensure (the heuristic is from the macros, not seen on a real stack: the fixture is Rust, whose closures are not named like MSVC lambdas). If it misses, an ensure simply stops as before.
- A `check` inside a lambda called by its own function looks like an ensure: with `stop_on_ensure` off it goes on and then fails as a crash.
- Exception names come from the host in English.
- The call stack panel and selecting a frame: ticket 06 (`DebugLocation.frame` gives the frame shown).


# Breakpoints: gutter, F9, persisted, bound and unbound

Status: done
Type: task
Blocked by: 02

## Acceptance

- Viewer gutter: click toggles a breakpoint on a line; F9 (`toggle_breakpoint`, configurable) on the cursor line; context menu "Toggle breakpoint". Only in `.cpp`, `.h`, `.hpp`, `.inl` files of the project and the engine.
- Display: filled red dot when bound, hollow when not bound yet (no session, or module not loaded), a tooltip with the reason. Lines of the stop location are highlighted by ticket 05.
- Persisted per project in the per-project state (`fennec-settings`), as path relative to the root (or `Engine/...`) and line; survive restart. Palette: "Remove all breakpoints".
- During a session, changes are sent at once (`setBreakpoints` per file); at session start all are sent before `configurationDone`.
- A breakpoint on a line with no code is moved by the host to the next line with code when it binds; the UI follows the `breakpoint` event.
- Tests: persistence round trip, relative and engine paths, per-file grouping of `setBreakpoints`, vitest for gutter state.

## Comments

## Answer

Done. Described in `docs/architecture.md` ("Breakpoints"); no new ADR.

- **Persistence**: `ProjectState.breakpoints` (`fennec-settings`): lines by file, the file relative to the project root or `Engine/...` (relative to the folder that contains `Engine/`), `/`-separated. Pure helpers in `fennec_debug::breakpoints`: `is_source_file` (`.cpp .h .hpp .inl`), `saved_path` (case of the root ignored, case of the rest kept; outside the project and `<engine>/Engine` → `None`), `resolve_saved` (project first if the file is there, else the engine for `Engine/...`, else the project path, kept even if the file is gone; `..` and absolute paths refused), `Breakpoints::{saved, load, lines, requests}`.
- **Session part**: `debug_load` when an Unreal project opens with the module on and when the module is turned on (not during a session); turning it off still forgets them in memory only. `debug_set_breakpoints` now refuses non-C++ files and files outside the project/engine (`Result`), saves at once (a `saving` mutex so the last change is written last) and sends to a running session; new `debug_clear_breakpoints` (palette "Remove all breakpoints") clears every file and sends one empty `setBreakpoints` per file during a session. A session starts with `Breakpoints::requests()` (one `setBreakpoints` per file) before `configurationDone`. `DebugStatus.breakpointRoots` (project root, `<engine>/Engine`) tells the frontend which files take breakpoints.
- **Frontend**: `lib/viewerBreakpoints.svelte.ts` (imported by `FileViewer` only while the module is on in an Unreal project): a gutter left of the line numbers, placed in a new module gutter slot of the viewer (`setModuleGutter` in `codemirror.ts`, a `Compartment`, empty otherwise). Click toggles; filled red dot = bound, hollow = not bound, tooltip = no session / module not loaded yet / the host's message / "set on line N, bound here" for a breakpoint the host moved (drawn on its bound line; toggling there removes it). "Toggle breakpoint" last in the code's context menu. F9 = `toggle_breakpoint` (new default key, configurable; info toast in a non-C++ file), `remove_all_breakpoints` (palette, no key). `debugState.ts`: breakpoints keyed by `pathKey`, `canHaveBreakpoints`, `gutterMarks`, `toggledLines`, `shownLine`; `debug.svelte.ts` re-reads the status when a project opens and each time the module is turned on, toggles optimistically (the backend event follows). en/fr strings.
- **Tests**: Rust — source extensions, saved paths (project / engine / outside / beside the engine folder / no engine), resolution (project first, engine, missing file kept, bad paths), save→load round trip, one `setBreakpoints` per file; `fennec-settings` round trip of `breakpoints` and an old state file without it. Vitest — path keys, `canHaveBreakpoints`, dots and tooltips by phase, moved breakpoints, toggling. All checks of the definition of done pass (fmt, clippy, `cargo test --workspace`, `npm run check`, `npm test`, `npm run build`; `viewerBreakpoints.svelte` and `debug.svelte` are their own chunks).

Left / for later tickets:
- Not checked by hand in the running app (needs an Unreal project): gutter look, F9 and the tooltip are covered by unit tests only. Ticket 10's manual check should include them.
- The stop location highlight is ticket 05.
- Breakpoints stay at their line when a file changes on disk (non-goal).

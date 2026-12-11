# Call stack panel

Status: done
Type: task
Blocked by: 05

## Acceptance

- Debug panel (side panel, like the AI panel, loaded only with the module) with a Call stack section: frames of the stopping thread (`stackTrace`, paged by 50, "Load more"), each `function — file:line` with the module name dimmed; frames without symbols as `module+0xoffset`, dimmed, not clickable.
- Click on a frame: opens the viewer at its file and line (project file, or engine file through the attached engine root, as `Engine/...` paths elsewhere) and selects it for the locals (ticket 07). The selected frame is marked.
- Engine frames can be folded ("Show engine frames" toggle, on by default) to show only project frames and the boundaries.
- Copy the stack as text (`function file:line` per line).
- Tests: frame formatting, folding of engine frames, path resolution project vs engine.

## Comments

## Answer

Done. Described in `docs/architecture.md` ("Call stack"); GLOSSARY gets "Engine frames". No new ADR.

- **Host**: each `stackTrace` frame now carries `moduleId` (the module's image, `UnrealEditor-Engine.dll`); a frame whose DbgEng name has no `module!symbol` form is named `image+0xoffset` (before, a bare module name lost the offset).
- **`fennec_debug::stack`** (pure): splits `module!function`, finds the frame's source on this machine with `location::local_source` (project file, or engine file through the engine root), and says whether it is in the project, the engine or neither (`origin_of`, case and separators ignored, `Bastion2` is not `Bastion`).
- **Session part**: the stop reads 50 frames (was 32) and `debugStopped` carries them (`stack: DebugStack`) with `stop`, a counter of the window's stops. New command `debug_stack(stop, start)` (async, `spawn_blocking`) for "Load more": next 50 frames of the stopped thread, refused if the debuggee went on before or during the call. IPC types `DebugFrame`, `DebugFrameOrigin`, `DebugStack`.
- **Debug panel** (`modules/debug/DebugPanel.svelte`): on the far right like the AI panel, loaded with `import()` only while a session exists and the module is on; resizable; open state, width and the "Engine frames" toggle are saved in the project layout (`debugPanelOpen`, on by default; `debugPanelWidth`; `debugEngineFrames`, on by default). A stop opens it; palette "Show / hide the Debug panel" (`debug_panel`, no default key). Call stack section: `function — File.cpp:42` with the module dimmed (full path and module in the tooltip); frames without a file on this machine (no symbols: `module+0xoffset`; or a PDB path not found here, CRT / Windows) are dimmed and not clickable. A click selects the frame (marked with an accent bar, `aria-current`; `DebugStop.selected` for ticket 07) and opens its line; the viewer's highlight follows the selected frame (`highlightedLocation`), the stop's frame at first. "Load more (50 of 120)" while frames remain; a page is added only if it follows the frames of the same stop (`withStackPage`). Copy: `function path:line` per frame read (the PDB path when not on this machine, the name alone without a line).
- **Folding** (`stackRows`): with "Engine frames" off, keeps the project's frames, the frame just above and just below each run of them (the boundaries: what the project called, what called the project), the top frame and the selected one; each run of the others is one "N engine frames" row (a click shows them all). A stack with no project frame is not folded.
- **Tests**: Rust — name splitting, origin project / engine / elsewhere, frames resolved (project moved, launcher engine path, no symbols, CRT not here), the session's `stack_view`, old layouts without the new fields; host integration — `moduleId` and paging with `startFrame`/`levels`. Vitest — frame formatting and clickability, copied text, selection and highlight, "Load more" (other stop, gap, end, after resuming), folding with boundaries and the selected frame, layout defaults / clamping / round-trip. All checks of the definition of done pass (fmt, clippy `-D warnings`, `cargo test --workspace`, `npm run check`, `npm test` 387 tests, `npm run build`: `DebugPanel` is its own chunk, no ineffective dynamic import).

Left / for later tickets:
- Not checked by hand in the running app (ticket 10): the panel's look, a real Unreal stack (engine frames with and without engine symbols, folding on a deep game-thread stack).
- Selecting a frame does nothing more yet: its locals are ticket 07 (`DebugFrame.id` is the host's frame id for `scopes`).
- The panel shows during the whole session (with "pause it to see its call stack" while running); closing it is remembered per project.
- Only loaded frames are folded or copied; the stack is the stopping thread's (no thread switching, a non-goal).

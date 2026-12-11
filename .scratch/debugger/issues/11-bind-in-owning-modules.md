# Bind breakpoints only in the modules that can hold the file

Status: done
Type: task
Blocked by: 01, 03

Found by ticket 10 on Powerz: with one breakpoint, attaching to the editor makes the debug host load the PDB of every loaded module (`GetSourceEntriesByLineWide` searches them all): 5 GB of private memory in under a minute and `setBreakpoints` unanswered after 2 minutes. The same lookup runs at the first stop of a launch and at each module load while a breakpoint is unbound.

## Acceptance

- `setBreakpoints` may carry, in `source.adapterData.modules`, the image names the file can be compiled into, as stems (`UnrealEditor-Powerz` matches `UnrealEditor-Powerz.dll`, `UnrealEditor-Powerz-Win64-DebugGame.dll`, a Live Coding patch `UnrealEditor-Powerz.patch_0.exe`, not `UnrealEditor-PowerzDebug.dll`).
- With stems, the host looks for the file only in the loaded modules they match, reading only those modules' line tables; a module load that matches no stem costs nothing. Without stems, the lookup is as before (every module).
- Fennec, for an Unreal project, gives each file the stem of its module: the nearest `*.Build.cs` above it (project, plugin or engine), `UnrealEditor-<Module>`. A file under no module gets no stems.
- Known limit, written in the architecture doc: a breakpoint in a header binds only in the module that owns the header, not in other modules that inline or instantiate it.
- Tests: stem matching; module of a source file (project, plugin, engine, none, nearest wins); the request carries the stems; host integration on the fixture: a breakpoint with a stem that matches binds, with a stem that matches nothing stays unbound.
- Ticket 10's scenario: attach to the Powerz editor with a breakpoint, host memory stays low.

## Comments

## Answer

Done. Described in `docs/architecture.md` ("Debug host", "Breakpoints"); no ADR (an implementation choice inside ADR-0012).

- **Host** (`host/mod.rs` `bind`, `host/engine.rs`): `setBreakpoints` reads `source.adapterData.modules` (image stems). With stems, the loaded modules are listed (`Engine::modules`, or the one just loaded), those whose image matches a stem (`paths::image_matches`: file name = stem then `.` or `-`, case ignored, `-` taken as `_` because DbgEng names a launched exe after its PDB, `fennec_debuggee.exe`) are searched one by one with the source line expression `` `module!file:line` `` (`Engine::module_name`, `Engine::source_offset`, `IDebugControl4::EvaluateWide`), the line and, failing it, the next ones (at most 40, `NEXT_CODE_LINES`; a result bound before the asked line is refused). A module load matching no stem does no lookup. Without stems, `GetSourceEntriesByLineWide` as before.
- **First attempt, dropped**: keeping `GetSourceEntriesByLineWide` but limited to the stem's modules (their symbols loaded, `SYMOPT_NO_UNQUALIFIED_LOADS` around the call): on Powerz the 335 MB `UnrealEditor-Powerz-Win64-DebugGame.pdb` alone took the host to 3.4 GB and the bind to about 100 s (the whole line table is read). The expression reads only what it needs.
- **Fennec**: `fennec_unreal::modules` (`source_module`: nearest `<Module>.Build.cs` above the file, not above a `Source` folder; `breakpoint_image_stems` → `UnrealEditor-<Module>`); the session adds them to every `setBreakpoints` (`Breakpoints::with_image_stems`, in `send_breakpoint_request`).
- **Measured on Powerz** (this laptop, Ryzen 7 6800U, 16 GB, DebugGame Editor, release build), breakpoint in `PzRenderingSaverSubsystem.cpp:33`:

| Scenario | Bound | Host private memory | Before the fix |
| --- | --- | --- | --- |
| Attach to a running editor, then `setBreakpoints` | answered in 1.5 s, verified | 202 MB (peak) | over 5 GB in 55 s, unanswered after 120 s (killed) |
| Launch with the breakpoint set before | 40 s after launch (when the project module loads) | 203 MB peak, 43 MB after | — (with stems but the whole-table lookup: 141 s, 3.5 GB) |
| Launch without breakpoint (reference) | — | 25–41 MB | — |

  The attached breakpoint was hit 8.5 s after attaching, stack `UPzRenderingSaverSubsystem::Tick` ← delegate ← `FTSTicker::Tick` ← `FEngineLoop::Tick` with engine file and line (engine symbols present).
- **Tests**: `paths::image_matches` (DebugGame, patch, `_`, not `PowerzDebug`), `source_module` (project, plugin, engine, nearest wins, stops at `Source`), `with_image_stems`; host integration: a breakpoint with the fixture's stem binds (exact line, and a blank line bound to the next line with code), one with a stem no module has stays unbound and never stops. All checks of the definition of done pass (fmt, clippy `-D warnings`, `cargo test --workspace` 634 tests, `npm run check`, `npm test` 401, `npm run build` via `tauri build`).

Left:
- A breakpoint in a header binds only in the module that owns it (documented limit).
- A file in the `Launch` module (compiled into the editor executable, not `UnrealEditor-Launch.dll`) gets the stem `UnrealEditor-Launch` and does not bind; rare.

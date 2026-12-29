# Spec: native debugger module (`debug`)

Status: ready-for-agent

Fennec stays a very light IDE. Now and then a user needs to debug something: they turn on the `debug` module (or it is already on and costs nothing), click **Debug**, and get breakpoints, stepping, the call stack and the locals of their Unreal C++ code, without opening Visual Studio or Rider. Decided with the author on 2026-12-10.

## Product principles

- **Light by default.** The module is off by default. On but unused, it allocates nothing beyond the breakpoint list and starts no process. The debugging engine runs in a separate process (`fennec.exe debug-host`) that exists only during a debug session; ending the session gives back all its memory. Fennec's idle RAM target (< 250 MB with an indexed Unreal project) does not move.
- **Debug is its own action.** F5 stays Play without a debugger. Debug is a separate button and shortcut; breakpoints and stepping have their own keys.
- **Read-only stays.** Breakpoints are set in the viewer gutter; the viewer never edits code.
- **Engine: DbgEng** (the WinDbg engine, part of Windows), for its native PDB support and Unreal's `Unreal.natvis`. Microsoft's `vsdbg` is excluded by its license. See [ADR-0012](../../docs/adr/0012-dbgeng-debug-host.md).
- **Never touch what Fennec did not start.** A process Fennec launched under the debugger is killed by Stop; a process it attached to is only detached from, never killed, even if the debug host crashes.

## Scope of this phase

- Language: **C++, Unreal projects**. C# (.NET, through `netcoredbg`) is a later phase; the debug host speaks DAP so it can be swapped in.
- Sessions: **the editor launched by Debug** (build, then `UnrealEditor.exe <uproject>` under the debugger) and **attach to a running process** (an editor or game started elsewhere).
- Features: **breakpoints and stepping** (continue, pause, step over / into / out, current line in the viewer) and **call stack and locals** (clickable frames, the selected frame's variables, expandable, shown through natvis).

## User flow

1. Settings > Modules: turn on "Debugger". Nothing is downloaded or started.
2. Click in the viewer gutter (or F9) to set a breakpoint. A hollow dot means "not bound yet" (the module is not loaded), a filled dot "bound".
3. Pick a configuration (DebugGame Editor is recommended: Development optimizes the project's code, so locals may show as optimized away; a hint says so) and click **Debug** (Alt+F5). Fennec builds as for Play, then starts the editor under the debug host. The log tail, Problems and Live Coding work as for Play.
4. At a breakpoint, an ensure or a crash, the editor pauses: Fennec comes to the front, the viewer opens the file at the line, the Debug panel shows the call stack and the locals. Continue (F5 while paused), Step over (F10), Step into (F11), Step out (Shift+F11), Pause (Ctrl+Alt+Pause), Stop (Shift+F5).
5. Or: palette "Attach to process…", pick an `UnrealEditor` process; Stop becomes **Detach**.
6. If the engine has no PDB files (launcher install without the "Editor symbols for debugging" option), the session still starts, with a notice: your code can be debugged, engine frames show as `UnrealEditor-Engine.dll+0x1a2b3c` and you cannot step into the engine; how to get them: Epic Games Launcher > Library > the engine version's ▾ menu > Options > check "Editor symbols for debugging" > Apply (several tens of GB). For a source or custom installed build, the notice says the build was made without symbols.

## Tickets

| # | Ticket | Blocked by |
| --- | --- | --- |
| 01 | Debug host: DbgEng in `fennec.exe debug-host`, DAP over stdio | |
| 02 | Module `debug`, crate `fennec-debug`, the session part | 01 |
| 03 | Breakpoints: gutter, F9, persisted, bound and unbound | 02 |
| 04 | Debug action for Unreal, engine symbols notice | 02 |
| 05 | Execution control and the stop location | 03, 04 |
| 06 | Call stack panel | 05 |
| 07 | Locals panel with natvis | 06 |
| 08 | Attach to a process, detach | 05 |
| 09 | README, GLOSSARY, architecture: positioning | 01-08 |
| 10 | Measures and manual check on Powerz (author's machine) | 01-09, 11 |
| 11 | Bind breakpoints only in the modules that can hold the file (found by 10) | 01, 03 |
| 12 | Expanding a value with two members of the same name freezes Locals (found by 10) | |
| 13 | The DebugGame editor is not seen as running (found by 10) | |
| 14 | "Stop at ensures" off still stops at a plain `ensure(x)` (found by 10) | |
| 15 | Debug sometimes stops in ntdll before the editor starts (found by 10) | |
| 16 | Natvis: FName, UObject and TMap show raw or wrong values (found by 10) | 12 |

## Non-goals (this phase)

- C#/.NET debugging, other project types, `-game` and packaged builds (attach covers them roughly).
- Watch expressions, conditional breakpoints, hit counts, logpoints, data breakpoints.
- Thread list and switching thread (the stack is the stopping thread's), memory view, disassembly, registers.
- Editing variable values, set next statement, edit and continue (Live Coding stays the way to patch code).
- Breakpoints that follow lines when a file changes on disk (they stay at their line number).
- The Microsoft public symbol server is off by default (setting); Fennec downloads nothing for this module.
- Linux and macOS.

## Definition of done for every ticket

- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and in `app/`: `npm run check`, `npm test`, `npm run build` all pass.
- New behaviour has tests (Rust unit or integration tests, vitest for pure frontend logic). Debug host tests debug a small Rust fixture executable built by cargo (MSVC target, so it has a PDB), never a real Unreal editor.
- UI text exists in `app/src/locales/en.ts` and `fr.ts`.
- `docs/architecture.md` (and an ADR when a decision is new and lasting) is updated when the ticket changes how something works.
- The module's frontend code is loaded only when it is on (dynamic `import()`, the `INEFFECTIVE_DYNAMIC_IMPORT` check holds).
- The ticket file gets `Status: done` and an `## Answer` section (what was done, what was left).

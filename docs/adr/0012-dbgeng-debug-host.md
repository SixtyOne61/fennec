# ADR-0012: Native debugging through DbgEng in a separate debug host speaking DAP

Status: accepted (2026-12-10)

## Context

Fennec was positioned as an IDE "without a debugger" (MVP spec: no debugger until after Phase 3). The author now wants an optional `debug` module to debug Unreal C++ code: breakpoints, stepping, call stack, locals, for the editor launched by Fennec and for a process attached to. Fennec must stay light, is Windows only, and is MIT/Apache licensed.

Engines considered:

- **vsdbg / cppvsdbg** (Microsoft, behind VS Code's C++ extension): its license allows use only with Visual Studio, VS Code and a few Microsoft products. Excluded.
- **lldb / lldb-dap** (LLVM, Apache-2.0 with LLVM exception): license fine and DAP ready-made, but it does not read `.natvis`, so `TArray`, `FString`, `TMap` and `UObject` show as raw structs; slower and heavier on the PDBs of `UnrealEditor` (hundreds of DLLs); a liblldb of 100+ MB to download.
- **DbgEng** (the WinDbg engine, `dbgeng.dll` and `dbgmodel.dll` in `System32`): native PDB support, natvis through its data model (Unreal ships `Engine/Extras/VisualStudioDebugging/Unreal.natvis`), proven on Unreal-sized processes, already on every Windows machine. Its API is COM, with no DAP: the debugging layer has to be written.
- **Launching an external debugger** (RAD Debugger, Visual Studio, Rider, WinDbg): little work, but the author wants the breakpoints, stack and locals inside Fennec.

## Decision

- The engine is **DbgEng**, used through COM from Rust (`windows` crate, `Win32_System_Diagnostics_Debug_Extensions`). Fennec loads the `dbgeng.dll` of the Windows SDK Debugging Tools (`Windows Kits\10\Debuggers\x64`) when present (newer), else the one in `System32`. **Nothing is redistributed**: Fennec calls a component of the user's system.
- DbgEng runs in a **separate debug host process**, `fennec.exe debug-host` (branched in `main` before Tauri, like `fennec.exe mcp`), started by `fennec-runner` in a job at the start of a debug session and ended with it. Fennec itself never loads DbgEng.
- Fennec and the host speak a **subset of the Debug Adapter Protocol** (Content-Length framed JSON on stdin/stdout). The host is a DAP adapter for DbgEng, so a later C# phase can start `netcoredbg` (MIT, DAP) instead with the same client.
- A process Fennec launches is created by the host (`CreateProcess2` with the provider's command line, env and cwd), so it inherits the host's job: Stop or a Fennec exit kills the whole tree. An attached process is attached with kill-on-exit off (`DebugSetProcessKillOnExit(FALSE)` semantics): if the host ends or crashes, the process is detached, never killed.
- Symbols come from the PDB files next to the binaries (project and engine). The Microsoft public symbol server is off by default (setting, with a local cache under `%LOCALAPPDATA%\Fennec\debug\symbols`).

## Consequences

- Memory: the PDBs of an Unreal editor cost the host hundreds of MB to a few GB while a session runs; all of it is given back when the session ends, and Fennec's own idle RAM is unchanged. A crash in DbgEng never takes Fennec down.
- Fidelity of locals depends on DbgEng's natvis support through the data model (`dbgmodel.dll`): it is not Visual Studio's, so some `Unreal.natvis` entries may display less well; ticket 07 measures and records the gaps.
- More code to own than with lldb-dap: event loop (`WaitForEvent` on one thread, `SetInterrupt` to break it), deferred source breakpoints bound on module load, stepping, stack walk, variables. The V1 scope keeps it bounded.
- `IsDebuggerPresent()` becomes true in the editor: Unreal's `ensure` and `check` then call `__debugbreak`. The host must report them as stops (setting to auto-continue on ensures) rather than as crashes.
- The positioning changes from "IDE without a debugger" to a light IDE with an optional debugger (ticket 09).

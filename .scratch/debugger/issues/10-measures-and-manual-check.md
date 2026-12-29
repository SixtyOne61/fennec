# Measures and manual check on Powerz (author's machine)

Status: ready-for-human
Type: task
Blocked by: 01, 02, 03, 04, 05, 06, 07, 08, 09, 11

## Acceptance

- Fennec's idle RAM with the module on and no session: unchanged against `docs/performance.md` (Powerz open and indexed).
- Debug on Powerz, DebugGame Editor: time from click (after the build) to the editor's main window, against Play; debug host RAM at the editor's main window and at the first breakpoint; RAM given back after Stop.
- Manual check: a breakpoint in a project `Tick` hits; step over/into/out; call stack with and without engine symbols; locals of `FString`, `TArray`, `TMap`, `FName`, `UObject*`, a `USTRUCT`; an `ensure` stops (and does not with `stop_on_ensure` off); a crash stops as exception; Live Coding a change while a session runs, then the breakpoint in the patched function (record what happens); attach to an editor started from the launcher, detach, editor still alive; kill the debug host from Task Manager while attached: editor still alive.
- Results in `docs/performance.md` and in the Answer of this ticket, with the natvis gaps of ticket 07.

## Comments

2026-12-11 (agent, scripted DAP session against the Powerz editor, DebugGame Editor rebuilt first: 825 actions, 30 min; engine `Powerz_UE5.7` 5.7.4 installed build, with PDBs):

- **Blocker: a breakpoint makes the debug host load every module's PDB.** Attach to a running Powerz editor, then `setBreakpoints` on `PzRenderingSaverSubsystem.cpp:33`: the host's private memory grows 0.1 → 5.1 GB in 55 s (free system memory 7.9 → 2.9 GB) and `setBreakpoints` has not answered after 120 s; a watchdog killed the host. Cause: `Engine::source_entries` calls `GetSourceEntriesByLineWide` with no module restriction, so DbgEng loads the symbols of every loaded module (hundreds of engine DLLs, with their full PDBs) to look for the file. The same happens at launch with a saved breakpoint (first stop binds over all modules) and on each module load while it is unbound. A first run of the same scenario also exhausted the machine's memory.
- Attach without a breakpoint: host 24 MB private while running; pause answered in 0.2 s; a 20-frame stack (Core, RenderCore, the exe) in 0.6 s, host then 189 MB (engine PDBs of the frames' modules).
- Detach: the host exits at once, the editor keeps running. Host killed (watchdog, `taskkill /F`) while attached: the editor keeps running.
- Window detection: the splash screen is titled `Unreal Editor - Powerz`; the editor's main window has to be told apart from it (the first "main window" times measured, 3–17 s, were the splash).

2026-12-11, continued (agent). Ticket 11 written and done (breakpoints bound only in the module that owns the file). What was measured and checked here, on **a laptop (Ryzen 7 6800U, 16 GB), not the author's workstation**: the Powerz editor reaches 6+ GB while it loads and died twice beside the debugger (free memory under 1.5 GB), so it never reached its main window under the debugger. Figures in `docs/performance.md` ("Debugger"). Driven by a Python script over DAP (`fennec.exe debug-host`, release build), not through Fennec's UI.

Done here:
- **Idle RAM**, Powerz open and indexed, `ai` off: 103.6 MB module off, 103.9 MB module on (unchanged).
- **Breakpoint in a project `Tick` hits**: `UPzRenderingSaverSubsystem::Tick` (`PzRenderingSaverSubsystem.cpp:33`), on attach (8.5 s after attaching) and bound at launch when the module loads (40 s).
- **Call stack with engine symbols**: `Tick` ← `TBaseUObjectMethodDelegateInstance::Execute` (engine header, project module) ← `FTSTicker` lambda / `FTSTicker::Tick` (Core) ← `FEngineLoop::Tick`, `GuardedMain`, `WinMain` (exe), `__scrt_common_main_seh`, kernel32, ntdll; engine frames have PDB paths `C:\UnrealEngine\Engine\Source\...` (Epic's build machine), which `location` rebases on the engine root.
- **Attach / Detach**: attach answers in 0.8-3.4 s, Pause in 0.2 s; Detach leaves the editor running; killing the host (`taskkill /F`) while attached leaves the editor running (twice).
- **Debug host memory**: see the table in `docs/performance.md`; after Stop / Detach the host process is gone.
- **Locals (natvis)**, first frame, partial (stopped by the low memory): `this` (`UPzRenderingSaverSubsystem*`) shows as a raw struct preview `{{UWorldSubsystem={…} USubsystem={…} …}}` and `UObjectBase` as `{ObjectFlags=RF_NoFlags (0) InternalIndex=69142 ClassPrivate={…} NamePrivate={...} …}`: **`Unreal.natvis`'s display of `UObject` and `FName` is not applied** (no "Cannot load" line, the file loaded). Likely cause, to confirm: their expressions use globals of Core (`GNameBlocksDebug`…) that DbgEng does not resolve unqualified. A not-yet-constructed `TSet` local shows its raw fields (`Elements=Invalid`), as expected at that line. Expanding `this` 3 levels took the host to 816 MB.

Left for the author's workstation (32 GB):
- Debug from the toolbar: time from click (after the build) to the editor's main window, against Play (Play alone reached its main window here only once, in 441 s right after a 30-minute rebuild: shaders and DDC; not a usable figure); host RAM at the main window and at the first breakpoint through the app; RAM after Stop.
- Steps over / into / out on a real editor (scripted, not reached here); call stack **without** engine symbols (this engine has them).
- Locals of `FString`, `TArray`, `TMap`, `FName`, `UObject*`, a `USTRUCT` (e.g. `_Actors` of this subsystem, a `TMap<AActor*, FPzRenderingSaverActor>` with `TArray`s, from line 35 on): which natvis displays work; confirm the `FName` / `UObject` gap above.
- `ensure` stops, and does not with `stop_on_ensure` off (`debug ensure` in the editor console); a crash stops as an exception (`debug crash`).
- Live Coding a change while a session runs, then the breakpoint in the patched function: with ticket 11, a patch image `UnrealEditor-Powerz.patch_0.exe` matches the stem, so the breakpoint should bind in it at its load; record what happens.
- Attach to an editor started from the launcher (here it was started by the script, outside Fennec); the attach picker's look and speed.
- Everything about the UI: toolbar, gutter, Debug panel, focus on stop, highlight, notices.

The script used here can be reused: ask for it, it is not kept in the repo.

2026-12-29 (agent), **on the author's workstation** (i7-12700KF, 32 GB), DebugGame Editor. The host was driven over DAP with the installed v0.12.1; the UI through WebView2's debugging port, in a debug build of `d905fca` with its own settings. Figures in `docs/performance.md`.

Works:
- **Debug from the toolbar**, breakpoint from the gutter and F9 (hollow, then filled), stop line, status bar, call stack, engine frames folded / shown, click on an engine frame (opens the engine's file), F5 / F10 / F11 / Shift+F11, Pause, Stop.
- **`ensure`** stops with the setting on. **Crash**: `debug gpf` stops as "Access violation … (second chance)"; `debug crash` is a Fatal log, and stops as "Debug break".
- **Attach** to an editor started outside Fennec (by a script, not the launcher): the picker opens in 0.2 s with the project's editor first, attached in 1.4 s; a breakpoint set while running hits; Detach, and killing the host, leave the editor running.
- Stop closes the editor in about 0.5 s and no debug host is left.

Found: tickets 12 (expanding `this` freezes Locals), 13 (DebugGame editor not detected), 14 (plain `ensure` stops with the setting off), 15 (rare stop in ntdll at launch), 16 (natvis gaps).

Left for a human:
- Live Coding during a session, then the breakpoint in the patched function (it needs an edit of Powerz's code).
- Fennec comes to the front at a stop (not conclusive by script), and the look and feel of the UI.
- Call stack without engine symbols; `FString` (ticket 16); attach to an editor started from the launcher.

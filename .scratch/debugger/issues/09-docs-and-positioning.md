# README, GLOSSARY, architecture: positioning

Status: done
Type: task
Blocked by: 01, 02, 03, 04, 05, 06, 07, 08

## Acceptance

- README: tagline and intro no longer say "without a debugger"; Fennec stays "a light, Unreal-oriented code IDE", with an optional debugger module (off by default, costs nothing until a session starts). New Features section "Debug (optional, off by default)". "What Fennec is not": drop "Not a debugger"; keep "not a full debugger IDE" only if it reads better (no watch, memory, threads in this version).
- `app/src-tauri/tauri.conf.json` `shortDescription` and `app/src-tauri/Cargo.toml` `description` follow.
- `docs/architecture.md`: crate `fennec-debug`, the debug host, the DAP client, the session part, data on disk (symbol cache when the MS server is on).
- GLOSSARY: check the entries added on 2026-12-10 (Debug session, Debug host, Breakpoint, Engine symbols) against what shipped.
- `.scratch/mvp/spec.md` line "No debugger": add "(lifted on 2026-12-10, see `.scratch/debugger/`)".

## Comments

## Answer

Done. Documentation only (plus the two package descriptions); no code, no new ADR.

- **README**: tagline "A light, Unreal-oriented code IDE for the coding agent you already use, with an optional debugger"; the intro says it also debugs Unreal C++ when needed, and the "stays light" paragraph says the module is off by default and costs nothing until a session starts (the engine lives in its own process for the session). New Features section "Debug (optional, off by default)": breakpoints, Debug (Alt+F5, F5 stays Play, DebugGame hint), stepping keys, call stack and locals with natvis, Attach / Detach (never kills what Fennec did not start), engine symbols and the Microsoft symbol server off by default; link to ADR-0012. Modules list gets "Debugger". "What Fennec is not": "Not a debugger" replaced by "Not a full debugger IDE" (no watch, conditional breakpoints, memory view, thread list, no C# yet), which sets expectations better than dropping it. Roadmap: a "Debugger" line, on `main`, not released yet.
- **Descriptions**: `tauri.conf.json` `shortDescription` "… code IDE with an optional debugger, …"; `app/src-tauri/Cargo.toml` `description` "… with an optional debugger".
- **`docs/architecture.md`**: already described the host, the DAP client, the session part and the symbol cache (tickets 01-08); added to the crate map what `fennec-debug` holds now (`fennec.exe debug-host`, stop location, stack, values, process list), the breakpoints in the per-project state row of "Data on disk", and that without the MS symbol server the debugger writes nothing.
- **GLOSSARY**: the 2026-12-10 entries checked against what shipped. Debug session: Build goes through Live Coding while the editor runs. Debug host: which `dbgeng.dll`, DAP over stdin/stdout. Breakpoint: C++ files of the project or engine only, may bind on the next line with code, stays at its line number. Engine symbols: how they are detected, source / custom builds.
- **`.scratch/mvp/spec.md`**: "(lifted on 2026-12-10, see `.scratch/debugger/`)" on the "No debugger" line.

Left:
- The README gives no RAM figure for the debugger: ticket 10 measures it on Powerz; the Performance section can take its numbers then.
- Historical records that say "without a debugger" (`.scratch/audit/audit-2026-12-04.md`, `.scratch/phase-4/`) are left as they were written.
- Checks: `tauri.conf.json` parses and `cargo metadata` reads the manifests; the full test suite was not run again since no code changed.

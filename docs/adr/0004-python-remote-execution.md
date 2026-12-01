# ADR-0004: Talk to the running editor through Python Remote Execution

Status: accepted (2026-12-01) — validated by a spike on UE 5.7.4 (installed build)

## Context

The `unreal` module must open an asset in the running editor and trigger Live Coding.

## Options

- **Python Remote Execution** (PythonScriptPlugin): UDP multicast discovery (`239.0.0.1:6766`, bound to `127.0.0.1`, TTL 0), then the editor connects back over TCP to a port we announce and runs Python commands. No C++.
- **Remote Control API**: HTTP on port 30010; needs a plugin; opening an asset editor is not clearly supported.
- **Fennec companion plugin** (C++): most robust, but must be compiled and adds code to the user's project.

## Decision

Python Remote Execution.

- Sessions launched by Fennec get it **without touching the project**, through command-line flags:
  `-EnablePlugins=PythonScriptPlugin -ini:Engine:[/Script/PythonScriptPlugin.PythonScriptPluginSettings]:bRemoteExecution=True`
- Sessions launched elsewhere need the plugin enabled in the `.uproject` and `bRemoteExecution=True` in `Config/DefaultEngine.ini`; Fennec offers to write both after confirmation.
- The `pong` payload carries `project_root`, so Fennec picks the editor of the open project when several run.
- Open asset: `unreal.get_editor_subsystem(unreal.AssetEditorSubsystem).open_editor_for_assets([unreal.load_asset(path)])`.
- Live Coding: `unreal.SystemLibrary.execute_console_command(None, 'LiveCoding.Compile')`.

## Spike results (2026-12-01, Sandbox project)

Discovery, `get_engine_version()`, opening `/Game/bp_test` and sending `LiveCoding.Compile` all succeeded. First discovery came ~5 min after launch (cold editor start), so discovery must be retried in the background, never awaited by the UI.

## Consequences

- Only the local machine is reachable (bind 127.0.0.1, TTL 0).
- When the editor is unreachable, asset paths stay copyable and Live Coding falls back to a clear error.

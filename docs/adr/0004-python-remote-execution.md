# ADR-0004: Talk to the running editor through Python Remote Execution

Status: proposed (2026-12-01) — to be confirmed by a spike on UE 5.7

## Context

The `unreal` module must open an asset in the running editor and trigger Live Coding.

## Options

- **Python Remote Execution** (PythonScriptPlugin): UDP multicast discovery, then TCP commands running Python in the editor. Needs the plugin enabled and "Enable Remote Execution" on. No C++.
- **Remote Control API**: HTTP on port 30010; needs a plugin; opening an asset editor is not clearly supported.
- **Fennec companion plugin** (C++): most robust, but must be compiled and adds code to the user's project.

## Decision

Python Remote Execution. Fennec detects whether it is enabled and offers to enable it after confirmation. When the editor is unreachable, asset paths stay copyable and Live Coding falls back to a clear error.

## Consequences

- Fennec sends Python snippets; only to the local machine (bind to 127.0.0.1).
- If the spike fails on 5.7, revisit with the companion plugin.

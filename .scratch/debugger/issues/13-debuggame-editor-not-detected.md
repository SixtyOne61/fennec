# The DebugGame editor is not seen as running

Status: ready-for-agent
Type: bug
Blocked by: none

Found by ticket 10 (2026-12-29). `EDITOR_EXES` in `crates/fennec-unreal/src/editor_process.rs` only holds `unrealeditor.exe` and `ue4editor.exe`; a DebugGame editor is `UnrealEditor-Win64-DebugGame.exe`. The status bar says "Editor not running" during a debug session and next to a DebugGame editor started elsewhere. Read in the code, not tried: what depends on `editor_running` (the Play and Debug guards, the build while the editor is open) is likely wrong too.

## Acceptance

- `UnrealEditor-<Platform>-<Configuration>.exe` counts as the editor of its project; `UnrealEditor-Cmd.exe` and its variants still do not.
- With a DebugGame editor open: the status bar says so, and Play, Debug and Build behave as with a Development editor.
- Unit tests on the names.

# The DebugGame editor is not seen as running

Status: done
Type: bug
Blocked by: none

Found by ticket 10 (2026-12-29). `EDITOR_EXES` in `crates/fennec-unreal/src/editor_process.rs` only holds `unrealeditor.exe` and `ue4editor.exe`; a DebugGame editor is `UnrealEditor-Win64-DebugGame.exe`. The status bar says "Editor not running" during a debug session and next to a DebugGame editor started elsewhere. Read in the code, not tried: what depends on `editor_running` (the Play and Debug guards, the build while the editor is open) is likely wrong too.

## Acceptance

- `UnrealEditor-<Platform>-<Configuration>.exe` counts as the editor of its project; `UnrealEditor-Cmd.exe` and its variants still do not.
- With a DebugGame editor open: the status bar says so, and Play, Debug and Build behave as with a Development editor.
- Unit tests on the names.

## Answer

Done, in `crates/fennec-unreal/src/editor_process.rs`.

- `is_editor_exe` replaces the list of two names: `UnrealEditor.exe` / `UE4Editor.exe`, alone or followed by `-<Platform>-<Configuration>` (Debug, DebugGame, Development, Test, Shipping; case ignored). `UnrealEditor-Cmd.exe` and `UnrealEditor-Win64-DebugGame-Cmd.exe` are still left out.
- Nothing else to change: the status bar, the guards of Play and Debug, Build with the editor open (Live Coding), Clean, the log replay, the MCP status and the installation of the source access plugin all go through this process list (read in the code).
- Unit tests on the names. Also tried on the real process list: a harmless program renamed `UnrealEditor-Win64-DebugGame.exe`, with a `.uproject` on its command line, is seen as the editor of that project.

Left: not checked by hand in the app with a real DebugGame editor (status bar, Play, Debug, Build).

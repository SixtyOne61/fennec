# Open a file at a line from the command line

Status: done
Type: task

Audit §2, opening 2. Today `path_arg` (`app/src-tauri/src/lib.rs`) takes a path only. Any tool (a terminal, an external agent printing `file:line`, an editor) should be able to open a file at a line in the running Fennec.

## Acceptance

- `fennec <path>:<line>` and `fennec <path>:<line>:<column>` are accepted, as well as `fennec <path> --line <n>`. Windows drive letters (`C:\a\b.cpp:42`) and paths with spaces are parsed correctly; a path that exists as written wins over a `:<n>` reading.
- Second instance (`on_second_instance`): when a window has a project whose root holds the file, that window is focused and the file opens in its viewer at the line (a new `UiEvent` or command routed to that window). When none does, a new window opens the project found for the file's folder (existing resolution rules) and then the file at the line.
- First launch (`fennec a.cpp:12` with no Fennec running) behaves the same.
- A file opened this way goes through the normal `navigate` path (viewer tab, back/forward history, recent files).
- Tests: argument parsing (drive letters, columns, `--line`, relative paths, flags), routing decision (which window).
- README "Install"/usage mentions it. No URL scheme (non-goal of the phase).

## Answer

Done on 2026-12-04.

- `app/src-tauri/src/cli.rs` (new, so it merges cleanly with the `fennec mcp` branch of `run()`): `parse_args` reads `<path>`, `<path>:<line>`, `<path>:<line>:<column>`, `--line <n>` / `--line=<n>` and `--column`. A path that exists as written wins over a `:<n>` reading; a drive letter (`C:\...`, `C:5`) is never a line; quotes and spaces are kept; an explicit `--line` disables the suffix reading. Relative paths resolve against the caller's cwd. `plan` turns a target into "path the window opens" plus "file to show"; `window_for_file` is the routing decision (the window whose project root holds the file, deepest root wins, case and slash insensitive).
- A file no provider detects (a `.cpp`, `.h`...) is shown in the viewer: the window opens the nearest folder above it that holds a project file (new `fennec_core::find_project_dir`, root files only, at most 10 levels), else the file's folder (plain folder mode). Project files and folders behave as before.
- Second instance: a window whose project root holds the file is focused and gets an `open-at` event; with none, a new window opens the project and then the file (`pending_goto` in `AppCore`, `pendingGoto` in the bootstrap). First launch uses the same plan (`launch_target`).
- Frontend: `openAt` (`actions.svelte.ts`) calls `navigate` (viewer tab, back/forward, recent files); `App.svelte` calls it after `openPath` for `pendingGoto` and listens to `open-at`. No UI string.
- Tests: `cli.rs` (drive letters, spaces, columns, `--line`, relative paths, flags, exists-wins, routing) and `find_project_dir` in `resolve.rs`. The old `path_arg` test was replaced by them.
- README and `docs/architecture.md` mention it. No URL scheme.
- **Left**: when the folder above the file holds several project files, the picker opens and the file is not shown after the choice.
- Review fix (orchestrator): `open-at` is sent with `emit_to` to the target window and listened with `getCurrentWebviewWindow().listen`; `emit` plus a global `listen` opened the file in every window.

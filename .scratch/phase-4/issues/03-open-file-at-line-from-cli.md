# Open a file at a line from the command line

Status: ready-for-agent
Type: task

Audit §2, opening 2. Today `path_arg` (`app/src-tauri/src/lib.rs`) takes a path only. Any tool (a terminal, an external agent printing `file:line`, an editor) should be able to open a file at a line in the running Fennec.

## Acceptance

- `fennec <path>:<line>` and `fennec <path>:<line>:<column>` are accepted, as well as `fennec <path> --line <n>`. Windows drive letters (`C:\a\b.cpp:42`) and paths with spaces are parsed correctly; a path that exists as written wins over a `:<n>` reading.
- Second instance (`on_second_instance`): when a window has a project whose root holds the file, that window is focused and the file opens in its viewer at the line (a new `UiEvent` or command routed to that window). When none does, a new window opens the project found for the file's folder (existing resolution rules) and then the file at the line.
- First launch (`fennec a.cpp:12` with no Fennec running) behaves the same.
- A file opened this way goes through the normal `navigate` path (viewer tab, back/forward history, recent files).
- Tests: argument parsing (drive letters, columns, `--line`, relative paths, flags), routing decision (which window).
- README "Install"/usage mentions it. No URL scheme (non-goal of the phase).

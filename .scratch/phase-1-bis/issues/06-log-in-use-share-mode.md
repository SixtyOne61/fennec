# Editor detection can block Unreal's log rotation

Status: done
Type: task

## Problem

`log_in_use` (`crates/fennec-unreal/src/log_tail.rs`) detects the editor by opening the log with `FILE_SHARE_READ` only and checking for a sharing violation. While that handle is open (briefly, every 2 s from the monitor and on each build/play), an editor starting up can neither open the log for writing nor rename the previous log to its backup. Rare, but it could make the editor start without a log or keep writing to the old one.

## Ideas

- Detect the editor process itself (process list, or the pid from remote execution) and keep the share-mode check as a fallback.
- Or open with `FILE_SHARE_READ | FILE_SHARE_DELETE` (rename stays possible) and accept the remaining write window.

Needs a quick experiment: start a real editor while the monitor polls fast.

## Decision (2026-12-02)

- Detect the editor process first: the pid from remote execution when known, else the process list (`UnrealEditor.exe` with this `.uproject` on its command line).
- Keep the share-mode check only as a fallback, opened with `FILE_SHARE_READ | FILE_SHARE_DELETE`.
- Expose "editor running" so the toolbar can show Live Coding only then (ticket 09).

## Acceptance

- Unit tests for the command-line matching (path case and quoting).
- Manual check by the author (ready-for-human part): start a real editor while the monitor polls fast; the log rotates and the editor writes to the new log.

## Comments

2026-12-02, implemented (`crates/fennec-unreal/src/editor_process.rs`):

- Process list (Toolhelp snapshot) + command line (`NtQueryInformationProcess`) of each `UnrealEditor.exe` / `UE4Editor.exe`. No editor running: `false` without touching the log. An editor naming this `.uproject`: `true`. The log probe runs only when an editor runs whose project cannot be told (unreadable command line, or opened from the project browser).
- The remote-execution pid is not used: it needs a Python round trip every 2 s, and the process list already covers editors launched by Fennec or by hand.
- Probe opened with `FILE_SHARE_READ | FILE_SHARE_DELETE`.
- Remaining: the author's manual check (start a real editor while Fennec polls; the log rotates and the editor writes to the new one).

2026-12-02: manual check validated by the author.

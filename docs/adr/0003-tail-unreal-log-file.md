# ADR-0003: Follow the Unreal editor log file, not stdout

Status: accepted (2026-12-01)

## Context

`UnrealEditor.exe` is a GUI application: its stdout is unreliable unless launched with `-stdout -FullStdOutLogOutput`, and that only works for sessions Fennec starts.

## Decision

Tail `<Project>/Saved/Logs/<Project>.log`. Detect new sessions by truncation or file recreation (Unreal renames the previous log to `<Project>-backup-<date>.log`). When Fennec opens while a session is running, replay the current file from the start. Sessions started outside Fennec are followed too.

## Consequences

- One code path for every session, whoever launched it.
- Only the current session is shown; backups are ignored.
- A second instance writes `<Project>_2.log`; for `-game` runs launched by Fennec we pass `-abslog=` to a known path so the right file is followed.

# Phase 1 bis: make the MVP usable

Status: ready-for-agent

Review of the Phase 1 MVP on 2026-12-01. Reported by the author: error notifications in a loop when launching a project, much of the UI flickers, overall UX and colors are not good.

## Fixed during the review (uncommitted on `main`)

- **Root cause of the notification loop and most of the flicker** (`crates/fennec-unreal/src/log_tail.rs`): after the editor log was replaced (new session: Unreal renames `<Project>.log` to a backup and recreates it), `LogTail` kept the old file's 64-byte head. Every later poll (4 Hz) saw a "different" head and started a new session again: Editor pane cleared, Editor problems cleared and re-parsed from the start, `alerted` reset so the "first error" toast fired again, forever. Fix: reset the head on a new session. Regression test extended (the old test file was shorter than the head, which hid the bug).
- **Alerts for history** (`app/src-tauri/src/session.rs`): opening a project while its editor already runs replays the current log; every past error/crash raised toasts (sticky for crashes) and OS notifications. The replayed backlog is now recorded silently; later lines and later sessions alert normally.
- **File viewer flicker** (`app/src/components/Workspace.svelte`): the lazy `import()` was re-created on every `app.viewer` change, so each click on a problem or console line blanked and remounted the viewer. It now depends only on whether a file is open.
- **Toast stacking** (`app/src/lib/state.svelte.ts`): an identical toast already on screen is replaced instead of stacked; auto-dismiss timers are cleared on dismiss.

## Open tickets

See `issues/`. Decisions taken in a grilling session with the author on 2026-12-02 are recorded in each ticket.

Order: 01 -> 05 -> 04 -> 06 -> 02 (palette + toolbar prototype) -> 07, 08, 10, 11, 12 -> 09 (needs the prototype and 06). Ticket 03 is closed and split into 07-12. Phase 2 starts once Phase 1 bis ships.

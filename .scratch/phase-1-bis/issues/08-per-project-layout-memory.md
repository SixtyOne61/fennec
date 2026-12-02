# Per-project layout memory

Status: ready-for-agent
Type: task

From 03. Decided 2026-12-02.

## Acceptance

- Persist per project, in the existing project state (`session.rs`, `update_project_state`, next to `selection`, `run_mode` and muted categories): viewer/panel split, active bottom tab, console level toggles, the Problems "group by file" toggle (ticket 11).
- Not persisted: search text, scroll position.
- Restored when the project is opened; missing or invalid values fall back to the defaults.
- Rust test for the round-trip of the new fields (old state files still load).

# Back / Forward navigation history

Status: ready-for-agent
Type: task
Blocked by: 05

Spec: "Viewer tabs and history". Decided 2026-12-01.

## Acceptance

- One history per window, across tabs, storing file and line.
- A new entry is pushed on each navigation (opening a file, jumping to a line from Problems, Ctrl+P, search, `path:42`); consecutive identical entries merged; Forward stack cleared on a new navigation.
- Alt+← / Alt+→ (configurable `navigate_back` / `navigate_forward`), plus the mouse back/forward buttons.
- Going back to a file whose tab was closed reopens it.
- Bounded size (e.g. 100 entries).
- Not persisted across sessions.
- Tests first (pure TS module): push, back, forward, merge, forward cleared, bound.

# Sidebar and Files view

Status: ready-for-agent
Type: task
Blocked by: 01

Spec: "Sidebar", "Tree actions", "Unreal assets", "Memory use". Decided 2026-12-01/02.

## Acceptance

- Left sidebar, full height between toolbar and status bar; viewer + bottom panel in the right column. Hidden on the welcome screen.
- Views: **Files** (this ticket) and **Search** (placeholder until ticket 04). Ctrl+B toggles the sidebar (configurable keybinding `toggle_sidebar`).
- Resizable width. Per project, in the existing workspace layout (`lib/layout.ts`, project state in `session.rs`): width, visibility, active view, expanded folders. Missing folders dropped silently; old state files still load.
- Tree lists folders on expand through ticket 01 (no full walk); only expanded folders kept; updated from watcher events; large folders virtualized.
- Excluded folders shown dimmed and collapsed, still expandable.
- Click opens a text file in the viewer. Binary files (e.g. `.uasset`) do not open the viewer: show "Binary file" with "Reveal in Explorer".
- Context menu: copy absolute path, copy relative path, reveal in Explorer, open in external editor.
- Command "Reveal active file" (palette + configurable keybinding, no default key). The tree does not follow the active tab otherwise.
- Strings in `en.ts` and `fr.ts`.
- Tests: layout sanitize round-trip with the new fields.
- Manual check on SpaceL (OneDrive) and Powerz (expanding `Content/`).

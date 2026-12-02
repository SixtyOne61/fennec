# Viewer tabs

Status: ready-for-agent
Type: task

Spec: "Viewer tabs and history". Decided 2026-12-01/02. Independent of 01-04: every file opening (Problems, tree, Ctrl+P, search) goes through the tabs once they exist.

## Acceptance

- Tab bar above the viewer. When the last tab closes, the viewer disappears and the bottom panel takes the whole column (as in the MVP).
- Opening a file already open switches to its tab (and line); no duplicates.
- Max 15 tabs; beyond, the least recently used unpinned tab closes. Tabs can be pinned (pinned tabs first, never auto-closed).
- Ctrl+W closes the active tab; Ctrl+Tab goes to the previous tab in MRU order (configurable keybindings).
- Only the active tab holds a CodeMirror view; inactive tabs keep path, line and scroll only.
- Open tabs, pins and active tab restored per project; tabs whose file no longer exists dropped silently; old state files still load.
- Tests first (pure TS module): dedupe, LRU eviction skipping pinned, MRU order, restore sanitize.

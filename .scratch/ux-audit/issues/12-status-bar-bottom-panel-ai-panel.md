# Status bar priorities, collapsible bottom panel, AI panel command, Problems kept mounted

Status: ready-for-agent
Type: task
Blocked by: 02, 05

Audit section B, Layout and Status bar (`.scratch/audit/audit-ux-2026-12-11.md`).

## Problem

- **Status bar** (`components/StatusBar.svelte`): `display: flex`, `white-space: nowrap`, no overflow handling. An Unreal project with editor state, connection, project index, engine index, semantic search, AI runtime, a download, crashes, counters, bell, update check and version can be wider than 1280 px; the right items (the bell) leave the screen. "Check for updates" takes permanent space.
- **Bottom panel**: the viewer split is held between 15 and 85 % (`layout.ts`); the bottom panel cannot be collapsed and the viewer cannot be maximized.
- **AI panel**: no command reopens it without asking a new explanation, while the Debug panel has one (`debug_panel`). Unknown: does closing it stop a running generation?
- **Problems**: unmounted on tab switch (`components/BottomPanel.svelte`), so the expanded rows are lost, while the consoles stay mounted "so filters, search and scroll survive tab switches".

## Acceptance

- **Status bar**: items get a priority; when the bar overflows (measured with a `ResizeObserver`, no polling), the lowest priorities collapse first to an icon with a tooltip, then hide. Order, lowest first: version, update check, engine index, project index, semantic, AI runtime / download, editor connection. Never hidden: build / run / debug state, crash segment, error and warning counters, bell. "Check for updates" shows in the bar only when an update was found or a check is running; it stays in the palette (`check_updates`). The version moves to the tooltip of the update item or to Settings (keep it reachable).
- **Collapsible bottom panel**: a command `toggle_bottom_panel` (default `Ctrl+J`, VS Code style; check it is free in `fennec-settings` defaults) and a double-click on the horizontal divider collapse the bottom panel to its tab bar (tabs stay visible; clicking a tab reopens it), giving the viewer the rest. The state is saved per project in the layout (`layout.ts`, `Layout` binding on the Rust side, old state files default to expanded). Automatic tab switches (`tabOnStart`, failed build → Problems) reopen a collapsed panel only when they switch tab.
- **AI panel command**: `toggle_ai_panel` in the palette (no default key), enabled while the module and its Explanations option are on. Closing the panel while an answer is generating stops it (`stopExplanation`), unless the code shows it is already stopped; say which in the answer.
- **Problems kept mounted** like the consoles (hidden with `visibility`), so expanded rows and scroll survive tab switches. Check that the Problems list costs nothing extra while hidden (no work per problem event beyond the existing reactive map).
- Tests (vitest): status bar priority / collapse order as a pure function; layout sanitizing of the new field; tab rules with a collapsed panel.
- Locales en / fr. Rust: the new `Layout` field with `ts-rs` binding and a round-trip test.

## Notes

- Ticket 05 rewrites the `Workspace.svelte` grid; build on it.
- Check by hand afterwards: 1280 px Unreal project with everything on: the bell stays visible; Ctrl+J; open an explanation, close the panel mid-answer, reopen it from the palette.

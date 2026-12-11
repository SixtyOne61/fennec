# Status bar priorities, collapsible bottom panel, AI panel command, Problems kept mounted

Status: done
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

## Answer

- **Status bar** (`components/StatusBar.svelte`, pure rule in `lib/statusBar.ts` `statusModes`): collapsible items, lowest priority first: update, engine index, project index, semantic, AI (runtime and download, one item), editor (state and connection, one item). When the bar overflows, every item collapses to its icon first (lowest first: its text goes to the tooltip), then they hide (lowest first). Never touched: build / run / debug state, crash segment, counters, bell. Widths come from one `ResizeObserver` (the bar through `bind:clientWidth`, the state, the fixed right group and each item in its current mode); a full width is kept once its item collapsed, to know when it fits again (an item never measured shows in full once, then gives way). No polling.
- **Update item**: shown only while a check runs / downloads or after a check found an update the user left for later (`update.available`, "Update x.y.z", a click asks again). "Check for updates" stays in the palette (`check_updates`). The version left the bar: tooltip of the update item ("Fennec vX") and the Settings footer.
- **Collapsible bottom panel**: `toggle_bottom_panel` (default `Ctrl+J`, free in `default_keybindings` and in the frontend), a chevron button at the right of the tab bar, and a double-click on the horizontal divider (it used to reset the split; the split keeps its value). Collapsed: the tab bar only, at the bottom; the viewer takes the rest; a click on a tab opens it; dragging the divider (beyond 4 px, so a double-click's jitter does not count) opens it at the new split. The content stays laid out (`visibility`, height 0) so scroll positions survive; the consoles count lines as "new" while collapsed. Saved per project: `Layout.bottom_collapsed: Option<bool>` (`None` = expanded for old state files), ts-rs binding regenerated, `sanitizeLayout` / `toSaved`.
- **Tab rules**: `autoSwitch` (`lib/tabs.ts`) wraps the automatic switches (`tabOnStart` on a process or debug session start, `tabOnBuildEnd` failed build → Problems, debug stop `stopShow`): a collapsed panel opens only when the tab actually changes. User requests (tab click, status counters, reveal from a toast or console, F8 without location, Ctrl+Shift+M) open it (`showTab`); Ctrl+Shift+M on a collapsed panel opens it on Problems.
- **AI panel**: `toggle_ai_panel` in the palette (no default key, listed under the `ai` module in Settings), enabled while the module and its Explanations option are on (`reason.noExplanations` otherwise). Closing it did **not** stop a generation before: the explanation state lives in `explain.svelte.ts`, so the answer kept streaming unseen. Now the close button and the command go through `closeAiPanel`, which calls `stopExplanation` while `isBusy`; the text written so far stays and shows when the panel reopens.
- **Problems kept mounted** like the consoles (hidden with `visibility`): unfolded rows and scroll survive tab switches. While hidden (or the panel collapsed), its list is frozen (`active` prop: the derived list returns its last value without reading the map), so a problem event costs nothing beyond the existing reactive map and the tab badges; the "keep selected row in view" effect waits until it is shown.
- Tests: `lib/statusBar.test.ts` (collapse / hide order), `lib/layout.test.ts` (`bottomCollapsed` sanitizing, round-trip), `lib/tabs.test.ts` (`autoSwitch` with a collapsed panel), Rust `layout_roundtrip_and_old_state_files_still_load` with the new field. Locales en / fr.
- `npm test`, `npm run check`, `npm run build`, `cargo test -p fennec-settings -p fennec-app`, `cargo clippy` pass.

**To check by hand**: 1280 px Unreal project with editor, index, engine index, semantic and AI runtime on: the bell stays visible, items turn into icons from the update / engine index side first, tooltips give their text; widening the window brings them back. Ctrl+J and a double-click on the divider collapse / expand; a click on a tab of a collapsed panel opens it; start a build with the panel collapsed on Build: it stays collapsed; fail a build: it opens on Problems; restart: the collapsed state is restored. Unfold a problem, go to a console and back: still unfolded, same scroll. Open an explanation, close the panel mid-answer: it stops; reopen from the palette ("Show / hide the AI panel"): the partial answer shows as stopped. Settings footer shows the version.

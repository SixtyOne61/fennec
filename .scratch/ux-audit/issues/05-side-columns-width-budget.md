# Shared width budget for the side columns; resilient dividers

Status: ready-for-agent
Type: task

Audit A6 (`.scratch/audit/audit-ux-2026-12-11.md`).

## Problem

`components/Workspace.svelte` caps **each** side column at `calc(100% - 325px)` (sidebar on the left, AI panel and Debug panel on the right), but not their **sum**, and each divider drag only looks at its own column (`box.width - 320`).

- Defaults at 1280 px with sidebar + AI + Debug: 280 + 380 + 340 + 15 = 1015 px, leaving 265 px for the code, below the 320 px each divider claims to keep.
- With saved widths up to 800 px each, the middle `minmax(0, 1fr)` column falls to 0 and the grid overflows.
- Dividers have no `pointercancel` / `lostpointercapture` handling (a drag interrupted by Alt+Tab can stay stuck in "dragging"), and no double-click to reset.

## Acceptance

- A pure function in `lib/layout.ts` computes the **shown** widths of the visible side columns from the saved widths, the window width and a middle-column minimum (320 px): when the sum does not fit, columns shrink, down to their own minimum (`SIDEBAR_MIN`, `AI_PANEL_MIN`, `DEBUG_PANEL_MIN`), the right panels before the sidebar; if it still does not fit at the minimums, the sidebar is not shown (not saved as hidden: it comes back when there is room). Saved widths are not changed by a window resize; only a drag changes them.
- `Workspace.svelte` uses that function for `grid-template-columns` (window width via a `ResizeObserver` or `bind:clientWidth` on `.body`).
- A divider drag clamps against the space the **other** visible columns leave.
- Dividers: `pointercancel` and `lostpointercapture` end the drag; double-click resets the column (or the viewer split) to its default.
- Tests (vitest, `layout.test.ts`): budget at 1280 / 1600 / 1920 px with every combination of visible columns, oversize saved widths, minimum reached.
- Frontend only.

## Notes

- Ticket 12 adds a collapsible bottom panel in the same file: keep the grid code readable.
- Check by hand afterwards: 1280 px window, open sidebar, an explanation and a debug session: the code stays ≥ 320 px; drag a divider and Alt+Tab mid-drag.

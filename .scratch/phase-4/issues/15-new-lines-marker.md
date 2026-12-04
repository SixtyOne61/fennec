# "New" marker on console panes

Status: done
Type: task

Asked by the author on 2026-12-04: when coming back to a console pane (Build, Run, Editor log), a thin "New" divider, like the "New messages" line of chat apps, shows where the lines that arrived while away begin.

## Acceptance

- Per pane, the app remembers the **last line seen**: a reference to the `Line` object (not an index: `LineBuffer` drops old lines in chunks), set when the user leaves the pane (switches bottom tab, closes the panel) and when the window loses focus while the pane is shown.
- Coming back (tab shown again, window focused again with the pane shown): when lines arrived after the last seen one, a divider labelled "New" ("Nouveau" in fr) is drawn above the first unseen **visible** line (level and category filters applied). Auto-scroll behaviour is unchanged; when auto-scroll is paused, the view does not jump.
- The divider stays until the user leaves the pane again (then a new marker is computed on the next return), or the pane is cleared (new build, new editor session). Lines seen while the pane is shown and focused never get a marker.
- If the last seen line was dropped from the buffer (trimmed), the divider goes above the first line kept.
- The tab activity dot (`app.activity`) keeps working as today.
- Memory: one object reference per pane; nothing else kept. The virtualized console stays virtualized (the divider is part of the row rendering, not an extra DOM node per line).
- Tests (vitest): marker position with filters, with trimmed buffers, cleared on pane clear, no marker when nothing new.
- Frontend only: `app/src/lib/console.ts`, `app/src/components/Console.svelte`, `app/src/lib/state.svelte.ts`, locales.

## Answer

Done on 2026-12-04.

- `app/src/lib/console.ts`: `LineBuffer.epoch` (bumped on clear only, not on trim), `firstUnseen` (pure: last seen `Line` reference plus the visible indexes, binary search, scan from the end of the buffer) and `NewMarker` (`leave`, `enter`, `reset`). One `Line` reference per pane at a time: the last line seen while the pane is away, the line the divider goes above while it is shown.
- `Console.svelte`: the pane is "seen" when `app.tab === pane && app.focused`. On true to false the last line is remembered; on false to true the marker is computed once (filters applied). No work per batch. The divider is part of the row (a top rule plus a small "New" tab, absolutely positioned), so row height and virtualization are unchanged; auto-scroll code is untouched. Clearing the pane drops the marker. `app.activity` is unchanged. Colors reuse `--accent` / `--on-accent` (already covered by `contrast.test.ts`).
- Locales: `console.new` ("New" / "Nouveau") and `console.newLines` (tooltip).
- Tests (`console.test.ts`): position, filters (hidden lines skipped, only-hidden arrivals give no marker), trimmed buffer (first line kept), clear (while shown and while away), nothing new, empty pane.
- Decisions: `state.svelte.ts` needed no change (the pane is seen/unseen from `app.tab` and `app.focused`; there is no closable bottom panel). A pane never visited yet counts every line as new on its first visit. If the filter changes while the divider is shown and hides its line, or that line is trimmed meanwhile, the divider disappears until the next return (it is not recomputed).
- Not checked: no visual check in the running app.
- Review fix (orchestrator): a pane never left before marks nothing on its first visit (a divider above every line said nothing).

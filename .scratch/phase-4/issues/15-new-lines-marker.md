# "New" marker on console panes

Status: ready-for-agent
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

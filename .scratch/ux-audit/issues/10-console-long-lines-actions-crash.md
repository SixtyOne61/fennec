# Console: long lines readable, actions on hover, Crash chip

Status: done
Type: task
Blocked by: 07

Audit section B, Console (`.scratch/audit/audit-ux-2026-12-11.md`).

## Problem

- Rows are `white-space: pre; overflow: hidden; text-overflow: ellipsis` (`components/Console.svelte`), with no horizontal scroll or wrap: UBT and MSVC errors are often wider than the pane and cannot be read. The action buttons (up to 3: copy context, external agent, ✨) are absolutely positioned over the end of the line and **hide the ellipsis**, so one cannot even tell the line is cut.
- These buttons show permanently on **every** error line: noisy in an error-heavy log.
- Crashes have their own level (`lvl-f`) but no chip to isolate them, while Problems has one.

## Acceptance

- **Long lines**: clicking a line selects it (a visible "selected" style); a selected line that is cut shows its full text in a details strip under the list (or expanded in place if the virtualization allows fixed-height rows to stay fixed; a strip is simpler and keeps `ROW` constant). The strip is selectable text and has the same actions as the line. Clicking a line that has a problem still navigates as today (keep the selection guard of ticket 07). A cut line shows a tooltip with its full text (`title`, capped at a few hundred characters).
- **Actions**: the buttons show only on hover and on the selected line; the text reserves no space for them otherwise, and the ellipsis stays visible.
- **Crash chip**: a "Crash" level chip in the console bar, styled like the Problems one; hidden levels are saved per pane like the others (`layout.ts` `LEVELS` accepts `f`; old state files unaffected).
- Virtualization unchanged: one DOM row per visible line, constant row height, no work per incoming batch beyond today's.
- Tests (vitest): layout sanitizing accepts `f`; any pure helper added.
- Locales en / fr.
- Frontend only.

## Notes

- Check by hand afterwards: a 400-character UBT error: readable; a log with 200 errors: no button wall; Crash chip hides / shows crash rows.

## Answer

- **Long lines** (`components/Console.svelte`): a click on a row selects it (`.selected` band); a drag that selects text still does nothing (ticket 07 guard), and a row with a problem still navigates after being selected. When the selected row cuts its text, a strip under the list shows the full text (selectable, wraps, scrolls past 30 % of the pane) with the same actions as the row and a close button. Rows keep `ROW = 18`. A cut row has a `title` with its text, capped at 400 characters.
- "Cut" is computed, not measured in the DOM: `isCut` (`lib/console.ts`) counts the columns (tabs to the next stop of 8) times the width of one monospaced column, measured on a canvas with the list's font when the list resizes; the room is the list width minus the row inset and, for error lines, the buttons.
- **Actions**: hidden by default; shown on hover and on the selected line, where the row gets a right padding the size of the buttons, so the ellipsis stays visible. One snippet renders them in the row and in the strip.
- **Crash chip**: "Crash" level chip (crash icon, `--crash` color, as in Problems); `layout.ts` `LEVELS` accepts `f`, old state files unchanged.
- Virtualization unchanged: one DOM row per visible line, nothing more per batch (the cut test runs per rendered row only).
- Tests: `displayColumns`, `isCut`, `lineTitle` (`console.test.ts`); layout keeps a hidden `f` (`layout.test.ts`). Locales en / fr: `console.levelCrash`, `console.fullLine`, `console.closeFullLine`.
- `npm test`, `npm run check`, `npm run build` pass.

**To check by hand**: a 400-character UBT error: tooltip on hover, click shows the full text in the strip, selectable, actions there; a log with 200 errors: no button wall, buttons on hover only, ellipsis visible; Crash chip hides / shows crash rows and is remembered per pane after reopening the project; the "Auto-scroll paused" button stays above the list, not over the strip; resizing the pane makes the strip appear / disappear for the selected line.

# Console: long lines readable, actions on hover, Crash chip

Status: ready-for-agent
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

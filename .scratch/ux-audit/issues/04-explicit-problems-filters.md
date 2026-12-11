# Explicit Problems filters (status bar counters, crash segment, reveal)

Status: ready-for-agent
Type: task

Audit A5 (`.scratch/audit/audit-ux-2026-12-11.md`).

## Problem

- The "N crash" segment of the status bar (`StatusBar.svelte`, `showCrashes`) hides errors, warnings and infos, and the filter **stays**. A later click on the error / warning counters only switches to the Problems tab: the panel shows "no match".
- `revealProblem` (toast "Show" button, console line without a file) wipes the whole user filter (`Problems.svelte`, effect on `app.reveal`), while F8 / Shift+F8 respect it (`problemOrder`).

## Acceptance

- Status bar: the error counter shows Problems filtered on errors, the warning counter on warnings (split the current single `counts` button into two buttons, each with its tooltip), the crash segment on crashes. Each sets source `all` and the severity filter it says, and leaves the text filter alone. The active severity chips in the Problems bar make the filter visible (they already do).
- `revealProblem` changes the filter only when the problem is hidden by it, and then only as much as needed (its source, its severity, the text filter if it does not match). When it changed something, a small bar at the top of the Problems list says so, with a "Restore filter" button that puts back the previous filter (and goes away on any filter change by the user).
- F8 / Shift+F8 unchanged.
- Pure functions in `lib/problems.ts` (filter for a counter, minimal widening for a reveal) with vitest tests.
- Locales en / fr for the new strings.
- Frontend only.

## Notes

- `app.problemsFilter` is shared state in `lib/state.svelte.ts`; the saved previous filter can live there too (memory only).
- Check by hand afterwards: click crash, then click errors: errors show. Filter on "editor", trigger a build error toast, click Show: the row shows, the bar offers to restore.

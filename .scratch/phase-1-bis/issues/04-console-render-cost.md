# Console re-render cost on every batch

Status: ready-for-agent
Type: task

## Problem

`app/src/components/Console.svelte`:

- `visible` returns `view.update(...).slice()`: a full copy of the index array (up to 50k numbers) on every 50 ms batch while logs stream.
- `categories` rescans all lines (up to 50k) on every batch while the category list is open.
- Rows are keyed by absolute index (`start + i`); when old lines are dropped (`DROP_CHUNK`), every visible row is re-created.

Under a chatty Unreal log this costs CPU and can cause jank.

## Acceptance

- Compute `total` and the visible window without copying the whole index array (e.g. a version counter and a slice of `start..end` only).
- Count categories incrementally (like `FilteredView`), reset on generation change.
- Unit tests in `lib/console.test.ts` for the incremental category counts.
- No visible behavior change; measure with a 50k-line log before/after and note it in `docs/performance.md`.

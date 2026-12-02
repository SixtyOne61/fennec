# Bottom panel: no tab stealing, console state kept

Status: ready-for-agent
Type: task

From 03. Decided 2026-12-02.

## Problem

- Every process start switches the bottom tab (`state.svelte.ts`, `process` event): the user loses Problems at every F5.
- `BottomPanel.svelte` wraps `Console` in `{#key app.tab}`: filters, level toggles, search and scroll reset at each tab switch.

## Acceptance

- A process start switches the tab only if the active tab is a console tab (Build/Editor/Run) or the panel is empty. Otherwise the target tab gets an activity badge, cleared when it is shown.
- A failed build switches to Problems, unless the user changed tab during the build.
- Each console (Build, Editor, Run) keeps its filters, level toggles, search text and scroll position in memory for the session (no `{#key}` remount).
- Tests for the tab-switch rule (pure helper).

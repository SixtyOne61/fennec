# UX review of the workspace

Status: wontfix
Type: grilling

## Problem

Feedback: "the overall UX is not very good". Concrete points found in the review:

- **Tab stealing**: every process start switches the bottom tab (`state.svelte.ts`, `process` event): Build on build, Editor/Run on launch. The user loses what they were reading (e.g. Problems) at every F5.
- **Console state lost on tab switch**: `BottomPanel.svelte` wraps `Console` in `{#key app.tab}`, so filters, level toggles, search text and scroll position reset at each tab switch.
- **No layout memory**: viewer/panel split, active tab and filters are not persisted per project.
- **Toolbar**: configuration, platform, target and mode are four unlabeled `<select>`; Build / Play / Run without build / Stop look alike; Live Coding is a full button even when no editor runs.
- **Toasts**: at most 5, the oldest dropped silently (sticky crash toasts included); no history.
- **Problems panel**: no keyboard navigation; single click opens the viewer while double click toggles details (ambiguous); no text filter; no grouping by file.
- **Empty states**: welcome screen and empty Problems give little guidance; plain-folder mode is a dead end.
- **Status bar**: the whole bar turns crash-colored (see 01, 02).

## Next step

Grilling session with the author to rank these and decide the target layout (maybe a quick prototype), then split into ready-for-agent tickets.

## Resolution (2026-12-02)

Closed after the grilling session, split into:

- 07 bottom panel (no tab stealing, console state kept)
- 08 per-project layout memory
- 09 toolbar
- 10 toasts
- 11 Problems panel
- 12 empty states
- status bar crash segment: in 02

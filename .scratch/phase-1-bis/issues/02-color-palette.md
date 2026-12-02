# Rework the color palette

Status: ready-for-human
Type: prototype

## Problem

Feedback: "the color choices are not very good". Observations in `app/src/app.css` and the components:

- The accent (orange `#c9672a` / `#f0914e`) sits right next to warning (`#a36a00` / `#e7b04a`) and error: Play, selected tabs, the build progress line and the command echo in the console all look like alerts.
- Warning console rows get a tinted background and error rows a red background plus bold (`Console.svelte`): an Unreal log with many warnings becomes a wall of yellow/red bands.
- Crash rows/items use magenta backgrounds; the whole status bar turns magenta for any crash.
- Beige light theme (`#f7f5f2`) with low contrast between `--bg`, `--bg-sunken` and `--bg-elev`: panels barely separate.
- Syntax colors are hard-coded in `FileViewer.svelte` (`--cm-*`) and not tuned for dark mode.
- The dark palette is duplicated (media query + `[data-theme="dark"]`).

## Proposal

1. Neutral base (gray, not beige) and an accent outside the warning/error hues (blue or teal); keep orange for the logo only.
2. Severity color on text/icon/left border only; background tint only for crash rows and the selected problem.
3. WCAG AA contrast for text on every surface, both themes.
4. Syntax colors as theme tokens; one source for the dark palette.

Prototype 2-3 palettes on the real Workspace (console fed with a real Unreal log) before choosing. Related: 03.

## Decision (2026-12-02)

- Principles 1-4 above accepted: gray base, accent outside warning/error hues (orange for the logo only), severity on text/icon/left border, background tint only for crash rows and the selected problem, WCAG AA in both themes, syntax colors as tokens, one source for the dark palette.
- Status bar: the whole bar no longer changes color. A colored "N crash" segment appears instead, clickable, opening Problems filtered on Crash.
- Prototype on a throwaway branch: a temporary toolbar switch between 3 palettes (blue, teal, indigo) on the real Workspace, with a real Unreal log replayed in the console. The same prototype mocks the new toolbar (ticket 09). The author picks; the winner is rewritten cleanly in `app.css` and the branch dropped.
- Needs a large real editor log (warnings, ensures, a crash) from the author: the fixture `editor-session.log` is too small (178 lines, no ensure, no crash).

# Toolbar

Status: done
Type: task
Blocked by: 02, 06

From 03. Decided 2026-12-02. Mocked first in the palette prototype (02).

## Acceptance

- The four `<select>` (configuration, platform, target, mode) become one summary button, e.g. `Development · Win64 · MyGameEditor ▾`, opening a keyboard-accessible popover with the four labeled fields. A command palette entry opens it too.
- Play is the only primary button. Build is secondary with its menu (Rebuild, Clean). "Run without build" moves into a menu on Play.
- Stop replaces Play while a process runs: "Stop build" during a build, "Stop" during a run.
- Live Coding is shown only while an editor runs (detection from 06), not merely disabled. Its shortcut stays; used with no editor, a short toast says why nothing happened.

## Comments

2026-12-02: implemented on `phase-1-bis` directly rather than as a throwaway mock (the code is the same either way); the author reviews it in the prototype build together with the palette, and changes go into this ticket.

2026-12-02: validated by the author.

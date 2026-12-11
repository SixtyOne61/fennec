# Toasts: pause on hover, no overlap with bottom-right controls and history

Status: ready-for-agent
Type: task
Blocked by: 01

Audit A8 (`.scratch/audit/audit-ux-2026-12-11.md`).

## Problem

Toasts are `position: fixed; right: 16px; bottom: 40px; width: 420px; z-index: 60` (`components/Toasts.svelte`). They cover:

- the console's "resume auto-scroll" button (bottom right of `Console.svelte`);
- the copy / agent / ✨ buttons of the last error lines;
- the bottom of the AI panel and of the Debug panel's locals;
- and the toast history popover (`ToastHistory.svelte`, `z-index: 70`, same corner) covers them in turn.

The 8 s timer (`toast()` in `lib/state.svelte.ts`) does not pause on hover; a message clamped to 3 lines can disappear while being read, with no way to read the rest in the toast.

## Acceptance

- **Position**: toasts move to the top right of the workspace, under the toolbar (VS Code / Rider style), so they never sit over the console's bottom-right controls or the side panels' bottom. Newest at the top. Keep the cap (`capToasts`) and the dedup.
- **Timer**: hovering a toast or focusing one of its buttons pauses its timer; leaving restarts it with at least 3 s left. Sticky toasts unchanged. The timer logic goes to `lib/toasts.ts` (pure, tested with fake timers).
- **Long messages**: a clamped message has a "Show more" / "Show less" toggle (expands in place); the history shows the full message.
- **History**: while the history popover is open, toasts are hidden (and their timers paused); new toasts go straight to the history with the unread count.
- Toasts are not hidden by modals (they already are above `.modal-backdrop`): keep that, but they must not take the focus.
- Register the history popover in the overlay stack of ticket 01.
- Tests (vitest) for the timer rules and the history interaction.
- Frontend only.

## Notes

- Check by hand afterwards: produce errors while the console is paused (scrolled up): the resume button stays clickable; hover a toast for 15 s; open the history while toasts arrive.

# Toasts: pause on hover, no overlap with bottom-right controls and history

Status: done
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

## Answer

- `lib/toasts.ts`: `ToastTimers` holds the countdowns (8 s, `TOAST_MS`). A countdown pauses while a hold applies (`hover`, `focus` on the toast, or `history` on all of them) and resumes with at least 3 s left (`MIN_RESUME_MS`); hover and focus are separate, so a toast whose button keeps the focus stays paused after the pointer leaves. Sticky toasts have no countdown. `admitToast(list, x, historyOpen)` decides where a new toast goes: dedup + cap on screen, or straight to the history while it is open.
- `lib/state.svelte.ts`: `toast()` uses both; `holdToast(id, reason, on)`; `setToastHistoryOpen(open)` with `app.toastHistoryOpen`.
- `Toasts.svelte`: top right under the toolbar (`top: 56px`), newest at the top, column empty space click-through (`pointer-events: none`), hidden while the history is open. Hover / focusin / focusout pause and resume. A message cut at 3 lines gets a "Show more" / "Show less" toggle (`ResizeObserver` on the clamp), expanded in place up to 40vh with its own scroll. Toasts take no focus.
- `ToastHistory.svelte`: its mount sets `app.toastHistoryOpen` (and its unmount clears it, even when the status bar goes away), next to its overlay-stack entry (already registered by ticket 01). The history already shows full messages. New toasts arriving while it is open land in its list (the unread count goes up and is cleared at once since the list is shown).
- Tests: `toasts.test.ts` (fake timers: expiry, hover 15 s, resume ≥ 3 s, hover + focus, sticky, restart on replace, history pause / resume, toast started while the history is open; `admitToast` dedup, cap, history open). `npm test`, `npm run check`, `npm run build` pass.
- To check by hand: produce errors while the console is scrolled up: the toasts are at the top right and the "resume auto-scroll" button stays clickable; hover a toast 15 s, it stays, then leave: it goes ≥ 3 s later; tab onto a toast button, same; a long error message shows "Show more"; open the history while toasts arrive: the on-screen toasts disappear, the new ones are listed, and closing it brings back the earlier ones with their remaining time (≥ 3 s). With a modal open, the toasts stay visible above it and the modal keeps the focus.

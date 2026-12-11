# Debug stops respect the user's tab and the closed Debug panel

Status: ready-for-agent
Type: task

Audit A4 (`.scratch/audit/audit-ux-2026-12-11.md`).

## Problem

`showStop()` in `app/src/lib/debug.svelte.ts` sets `app.tab = "debug"` and `app.layout.debugPanelOpen = true` on **every** stop, so after every F10 / F11 / Shift+F11.

- This contradicts the rule of `lib/tabs.ts` ("The user's reading wins: a process start never takes them away from Problems"): someone reading Problems while stepping is pulled away at each step.
- The ✕ of the Debug side panel lasts one step.

## Acceptance

- The bottom tab on a stop follows `tabOnStart` (switch from a console tab or an empty Problems panel; otherwise mark `app.activity.debug`). A stop caused by an **exception** (crash, ensure: `stop.reason === "exception"`) may still switch, like a crash toast is sticky.
- The Debug side panel opens on the **first** stop of a session and on an exception stop. If the user closed it during the session, later ordinary stops (steps, breakpoints) leave it closed. A new session starts fresh. The palette command `debug_panel` and any explicit user action still open it.
- The viewer still shows the stop's line (`revealLine`) on every stop: that is the point of stepping.
- The window still comes to the front (backend), unchanged.
- Pure rule in `lib/debugState.ts` (or `tabs.ts`) with vitest tests: first stop, later step with panel closed by the user, exception stop, new session, user on Problems with problems vs on a console tab.
- Frontend only.

## Notes

- `app.layout.debugPanelOpen` is persisted per project (`layout.ts`); "closed by the user during this session" is session state, not layout: keep it in `debug.svelte.ts`.
- Check by hand afterwards: break, open Problems, F10 several times: Problems stays, the viewer follows the line; close the Debug panel, F10: it stays closed.

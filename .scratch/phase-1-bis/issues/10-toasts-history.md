# Toasts: crash never dropped, history

Status: ready-for-agent
Type: task

From 03. Decided 2026-12-02.

## Problem

`toast()` (`state.svelte.ts`) keeps the last 5 (`slice(-4)`) and drops the oldest silently, sticky crash toasts included. No history.

## Acceptance

- At most 5 toasts on screen; a crash toast is never dropped by the cap, only dismissed by the user.
- Dropped or dismissed toasts go to a session history (memory only, 100 entries max).
- A bell icon with an unread count in the status bar opens the history.
- Unit tests for the cap and the history.

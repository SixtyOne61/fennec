# Remote execution discovery retries on every call

Status: done
Type: task

## Problem

`AppCore::remote()` (`app/src-tauri/src/core.rs`) calls `RemoteExecution::start()` again on every call after a failure (UDP port 6766 taken, e.g. by another tool). The editor monitor calls it every 2 s per window (`session.rs`, `start_monitor`), so it rebinds sockets and prints to stderr in a loop, and the UI never says discovery is unavailable.

## Acceptance

- Back off after a failure (retry at most every 30 s) instead of on every call.
- Surface "discovery unavailable" once (status bar tooltip or a single notice), not repeatedly.
- Test the back-off (injectable clock or small helper).

## Comments

2026-12-02: the monitor actually called `remote()` once at start, so a failed discovery was never retried there (connected stayed false for the window's life), while user actions (Live Coding, open asset) retried on every call. Fixed both: one 30 s back-off in `AppCore`, the monitor asks every tick through it, and the error is shown as a status bar item with a tooltip.

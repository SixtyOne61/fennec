# Remote execution discovery retries on every call

Status: ready-for-agent
Type: task

## Problem

`AppCore::remote()` (`app/src-tauri/src/core.rs`) calls `RemoteExecution::start()` again on every call after a failure (UDP port 6766 taken, e.g. by another tool). The editor monitor calls it every 2 s per window (`session.rs`, `start_monitor`), so it rebinds sockets and prints to stderr in a loop, and the UI never says discovery is unavailable.

## Acceptance

- Back off after a failure (retry at most every 30 s) instead of on every call.
- Surface "discovery unavailable" once (status bar tooltip or a single notice), not repeatedly.
- Test the back-off (injectable clock or small helper).

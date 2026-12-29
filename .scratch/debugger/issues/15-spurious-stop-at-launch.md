# Debug sometimes stops in ntdll before the editor starts

Status: ready-for-agent
Type: bug
Blocked by: none

Found by ticket 10 (2026-12-29): on 1 launch out of 7, the first one of a freshly built host, the session paused at once with "Unreal ensure / check (debug break)", stack `LdrInitializeThunk` in ntdll, no source. It is the initial loader break. Continue works.

In that launch `.nvload` said "The debugger does not have a current process or thread", which the others did not: `start()` took its first `Wait::Break` before the process existed. Likely cause, to confirm: `Engine::wait` ignores the result of `WaitForEvent`, and reads `DEBUG_STATUS_BREAK` when the 200 ms wait ends before the (slow, cold) process creation. The real initial break is then reported as a stop.

## Acceptance

- `start()` goes on only once the process exists and is stopped at its initial break.
- A slow process creation does not show a stop (a test, or the reason why it cannot have one).

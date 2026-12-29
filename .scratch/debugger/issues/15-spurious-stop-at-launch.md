# Debug sometimes stops in ntdll before the editor starts

Status: done
Type: bug
Blocked by: none

Found by ticket 10 (2026-12-29): on 1 launch out of 7, the first one of a freshly built host, the session paused at once with "Unreal ensure / check (debug break)", stack `LdrInitializeThunk` in ntdll, no source. It is the initial loader break. Continue works.

In that launch `.nvload` said "The debugger does not have a current process or thread", which the others did not: `start()` took its first `Wait::Break` before the process existed. Likely cause, to confirm: `Engine::wait` ignores the result of `WaitForEvent`, and reads `DEBUG_STATUS_BREAK` when the 200 ms wait ends before the (slow, cold) process creation. The real initial break is then reported as a stop.

## Acceptance

- `start()` goes on only once the process exists and is stopped at its initial break.
- A slow process creation does not show a stop (a test, or the reason why it cannot have one).

## Answer

Done (2026-12-29). Cause confirmed by calling DbgEng directly: when `WaitForEvent` times out it returns `S_FALSE` (which the `windows` wrapper hides), and `GetExecutionStatus` then reads `DEBUG_STATUS_BREAK`, before the process exists **and also whenever the target simply runs**.

- `Engine::wait` reads the HRESULT: a time out is `Wait::Running`, whatever the status says. So `start()` goes on only at the real initial break.
- The same misreading happened on every 200 ms slice of a running target: the host took it for a silent stop and resumed. A step longer than 200 ms was therefore reported as finished while the target still ran. Fixed by the same change.
- Those false resumes had a useful side effect: they put the status back to `GO`, without which DbgEng ignores `SetInterrupt` (pause stopped working without them). `Engine::break_in` now does it explicitly.

Found while handling the review, and fixed:

- `setBreakpoints` during a step dropped the step and let the target run. It is now reported as a pause, on the thread that was stepping (not when a `disconnect` / `terminate` waits).
- Replacing a placed breakpoint could crash the host (older than this ticket): DbgEng does not count the references of its breakpoints, so the `Release` after `RemoveBreakpoint2` used freed memory. No `Release` any more.
- A pending interrupt made DbgEng give up loading symbols: frames without names, and a break-in taken for a "Debug break". It is cleared after each wait that did not time out, and the break-in is told by address.

Left as is: the reader's exit interrupt (`SetInterrupt(DEBUG_INTERRUPT_EXIT)`) does not shorten a wait. Measured with and without it, a request while the target runs is answered within 0 to 200 ms, the slice. A step that runs into an `ensure` with "Stop at ensures" off still loses its step.

Consequence: modules loaded while a step runs are bound when it ends, as `resume` already documented; the false stops used to bind them earlier, by accident.

Tests: `a_wait_that_ends_before_the_process_exists_is_not_a_stop` (waits of 0 ms stand for a slow creation) and `a_step_over_a_slow_line_ends_on_the_next_one` (both fail without the first fix); in `tests/host.rs`, a breakpoint set during a step, one set while running after a stop, a disconnect during a step. Not tried on a real Unreal editor.

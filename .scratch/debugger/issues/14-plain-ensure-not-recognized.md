# "Stop at ensures" off still stops at a plain `ensure(x)`

Status: ready-for-human
Type: bug
Blocked by: none

Found by ticket 10 (2026-12-29), with `stop_on_ensure = false` and `debug ensure` in UE 5.7.4: the session stops ("Debug break"). `is_ensure_break` expects the break in a lambda, which is only true of `ensureMsgf` / `ensureAlwaysMsgf` (`UE_ENSURE_IMPL2`). `ensure` and `ensureAlways` (`UE_ENSURE_IMPL`) call `UE::Assert::Private::ExecCheckImplInternal`, then break in the function itself, like `check`. The break's line can also be wrong in the optimized engine.

## Acceptance

- With the setting off, `ensure`, `ensureAlways`, `ensureMsgf` and `ensureAlwaysMsgf` do not stop; `check`, a Fatal log and a crash still do.
- Telling `ensure` from `check` does not rest on the frames' names alone (the call just before the break, for instance).
- Checked on Powerz with `debug ensure`, and with an `ensureMsgf` (not tried by ticket 10).

## Answer

Code done (2026-12-29); the check on the Powerz project is left (see the end). With the setting off, the host now tells an ensure by the assertion function called just before the break, not by the frames' names:

- `Engine::last_return` reads the return address the last call left just under the top of the stack; `Engine::break_cause` goes back from there over the function's `call`s (`exceptions::calls_before`) to the nearest one that decides (`exceptions::break_cause`): `ExecCheckImplInternal` / `Assert::Private::EnsureFailed` is an ensure; `FDebug::CheckVerifyFailed…` / `IsDebuggerPresent` (Fatal log, `UE_DEBUG_BREAK`) is not. Not only the last call: 890 `ensureMsgf` of Powerz's DebugGame module destroy an `FString` before the break. An older ensure call counts only if nothing but destructors / `FMemory::Free` ran since, on the same source line: `ensure(Ptr); Foo(); __debugbreak();` stops.
- The bytes before the `int3` are not used: in the optimized engine, `debug check` jumps to the `int3` of the `ensure` next to it. This is also why the break's line can be wrong (`check` shown at the line of another assertion); the line shown is not corrected.
- The frames' names remain only as a fallback for engines without these functions (written for older UE 5 versions, not tried on one).

Tests: call decoding and causes (unit); ensure through an import, `ensureMsgf` with a call in between, `check` sharing an ensure's `int3`, a break after an ensure that passed and another call, direct or virtual (`tests/host.rs`, debuggee mode `asserts`).

Checked on Powerz's engine (5.7.4, Development), setting off, over DAP, in a commandlet on **an empty project** (the Powerz editor was open and in use, so a second one was not started):

- go on: `debug ensure`, `debug ensurealways`, an `ensureMsgf` (`ConfigUtilities.cpp:387`, a cheat variable set from an ini file);
- stop: `debug check`, `debug crash` (Fatal log), `debug gpf`.

A C++ program with copies of the 5.7 macros, built with `/Od` (as DebugGame) and `/O2`, gives the same results, also with `FString` arguments, a `checkf` in a lambda, a `UE_DEBUG_BREAK`, and a `__debugbreak()` after an ensure that passed (stops).

**Left for a human, needed before `done`** (the Powerz editor was in use by another session): on Powerz, DebugGame Editor, "Stop at ensures" off, Debug, then `debug ensure` and an `ensureMsgf` of the project's module go on, and `debug check` stops.

Known limits: `ensureAlwaysMsgf` was not triggered (same macro as `ensureMsgf`). With incremental linking, an ensure called directly in its own module (not through an import) still stops.

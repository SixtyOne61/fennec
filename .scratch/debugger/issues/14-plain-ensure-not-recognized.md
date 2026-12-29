# "Stop at ensures" off still stops at a plain `ensure(x)`

Status: ready-for-agent
Type: bug
Blocked by: none

Found by ticket 10 (2026-12-29), with `stop_on_ensure = false` and `debug ensure` in UE 5.7.4: the session stops ("Debug break"). `is_ensure_break` expects the break in a lambda, which is only true of `ensureMsgf` / `ensureAlwaysMsgf` (`UE_ENSURE_IMPL2`). `ensure` and `ensureAlways` (`UE_ENSURE_IMPL`) call `UE::Assert::Private::ExecCheckImplInternal`, then break in the function itself, like `check`. The break's line can also be wrong in the optimized engine.

## Acceptance

- With the setting off, `ensure`, `ensureAlways`, `ensureMsgf` and `ensureAlwaysMsgf` do not stop; `check`, a Fatal log and a crash still do.
- Telling `ensure` from `check` does not rest on the frames' names alone (the call just before the break, for instance).
- Checked on Powerz with `debug ensure`, and with an `ensureMsgf` (not tried by ticket 10).

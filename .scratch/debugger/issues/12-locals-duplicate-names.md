# Expanding a value with two members of the same name freezes the Locals section

Status: ready-for-agent
Type: bug
Blocked by: none

Found by ticket 10 on Powerz (2026-12-29). Expanding `this` (a `UPzRenderingSaverSubsystem`) stays on "Reading…" for ever, though the host answers in 0.11 s: its 15 children hold `StaticClassFlags` several times (one per base class). `localsRows` keys a row by the names from the frame down to it (`childKey`), and `DebugLocals.svelte` uses that key in its `{#each}`: Svelte throws `each_key_duplicate` and the section stops updating. Any expanded `UObject` is concerned.

## Acceptance

- `this` of a `UObject` class expands; members of the same name all show, and each expands on its own.
- Row keys are unique (the rank among the siblings of the same name, for instance), and still match from one stop to the next so what was expanded opens again.
- A vitest case with two siblings of the same name.

# Expanding a value with two members of the same name freezes the Locals section

Status: done
Type: bug
Blocked by: none

Found by ticket 10 on Powerz (2026-12-29). Expanding `this` (a `UPzRenderingSaverSubsystem`) stays on "Reading…" for ever, though the host answers in 0.11 s: its 15 children hold `StaticClassFlags` several times (one per base class). `localsRows` keys a row by the names from the frame down to it (`childKey`), and `DebugLocals.svelte` uses that key in its `{#each}`: Svelte throws `each_key_duplicate` and the section stops updating. Any expanded `UObject` is concerned.

## Acceptance

- `this` of a `UObject` class expands; members of the same name all show, and each expands on its own.
- Row keys are unique (the rank among the siblings of the same name, for instance), and still match from one stop to the next so what was expanded opens again.
- A vitest case with two siblings of the same name.

## Answer

Done, in `app/src/lib/debugLocals.ts`.

- A row key is still the names from the frame down, plus the rank among the siblings of the same name from the second one on (`childKey(parent, name, rank)`; the first keeps the plain name). The rows, the lookup of a clicked value (`variableAt`) and what opens again at the next stop (`toRestore`) all take their keys from one function, `keyedChildren`, so they cannot disagree. Shadowed locals of a frame are covered too.
- The match from one stop to the next is by name and rank: if the siblings of the same name change order or number, another one of them may open.
- Vitest: three siblings of the same name over two pages (unique keys, each found and expanded on its own, the same one opens again at the next stop). `npm run check` and `npm test` pass.

Left: not checked by hand on `this` of a `UObject` in a real Powerz session.

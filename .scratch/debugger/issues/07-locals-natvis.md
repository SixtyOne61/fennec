# Locals panel with natvis

Status: done
Type: task
Blocked by: 06

## Acceptance

- Locals section of the Debug panel for the selected frame: parameters, locals and `this`, name / value / type, a tree expanded on demand (children fetched only on expand, paged by 100).
- Values through DbgEng's data model with natvis: the host loads `Engine/Extras/VisualStudioDebugging/Unreal.natvis` of the project's engine, the project's own `*.natvis` (under `Source/` and `Plugins/`), and `extra_natvis`. So `FString` shows its text, `TArray` its `Num` and elements, `FName` its string, `UObject*` its name and class, where `Unreal.natvis` allows it.
- Values longer than 1,000 characters are cut with "…"; "optimized away" and unreadable memory are shown as such, never as errors.
- Copy value; values are never sent anywhere else.
- Record in the Answer which `Unreal.natvis` types display well, partly or not at all through DbgEng (checked on Powerz in ticket 10 if not here).
- Tests: with the fixture of ticket 01 and a test `.natvis` for a fixture type (display string and expanded items), paging of children, cut values.

## Comments

## Answer

Done. Described in `docs/architecture.md` ("Locals"; the "Debug host" paragraph updated); GLOSSARY gets "Natvis" (and Raw View). No new ADR (ADR-0012 already chose DbgEng for its natvis).

- **Data model instead of symbol groups**: the legacy symbol group does not apply natvis, so the host now reads locals through DbgEng's data model (`host/model.rs`: `IHostDataModelAccess` on the client → `IDataModelManager` / `IDebugHost`, the engine behind `dx`). **Found**: the `dbgeng.dll` of Windows (System32, 10.0.26100, no Debugging Tools installed and no `dbgmodel.dll` beside it) has it, with `dx` and `.nvload`; the natvis files Rust embeds in its PDBs are applied too. The symbol group code is gone; without a data model, `scopes` answers an error.
- **Natvis files**: `launch` / `attach` carry `natvis` (`fennec_debug::values::natvis_files`: the engine's `Engine/Extras/VisualStudioDebugging/Unreal.natvis` if there, the project's `*.natvis` under `Source/` and `Plugins/` — `Intermediate`, `Binaries`, `Saved`, `Content`, `DerivedDataCache` and hidden folders skipped —, then `extra_natvis`), loaded with `.nvload` at the first stop (`Engine::execute` now captures a command's output). A file that fails is an `important` `output` line ("Cannot load …") and the session goes on. Checked here: UE 5.5's `Unreal.natvis` loads without error.
- **Values**: `scopes` makes the frame the engine's scope and evaluates `@$curframe.LocalVariables` (parameters, locals, `this`). Children: an object with natvis → its natvis items (keys), `[Raw View]` (base classes + fields), then iterated items `[0]`, `[1]`… (`ArrayItems` & co.); without natvis → base classes + fields; a pointer → `0x… {pointee display}` and the pointee's children (so `UObject*` gets `UObjectBase`'s natvis); a struct without display → `{x=2 y=3}` (first 4 fields); methods skipped. Values cut at 1,000 characters + "…". Error objects become `<optimized away>` / `<unreadable memory>` (also a pointer whose pointee's first byte cannot be read, `IDebugHostMemory::ReadBytes`) / `<unavailable>`, which the panel translates and shows dimmed in italics, never as an error.
- **Pages**: `variables` takes `start` / `count` (at most 100, the default) and answers `more`; iterated items are pulled from the model iterator only as far as the asked page (a `TArray` of a million is never walked). References are model objects kept until the debuggee goes on.
- **Fennec side**: commands `debug_locals(stop, frame)` (first page of a frame's locals) and `debug_variables(stop, reference, start)`, async, refused once the debuggee went on; IPC `DebugVariables`, `DebugVariable`, `DebugUnavailable`. Panel: Locals section under the call stack (`modules/debug/DebugLocals.svelte`, in the panel's chunk), name = value, type dimmed, tooltip with type and value (for "optimized away", the hint about DebugGame), arrow to expand, "Load more (N read)", "Copy value" on hover (clipboard only; values go nowhere else). Locals are read only while the panel shows; what was expanded stays expanded at the next stop (by name path) and is read again; a page is added only if it follows those of the same stop (`lib/debugLocals.ts`).
- **Tests**: Rust — `values` (cut incl. multibyte, error names, page bounds, reading a `variables` answer, natvis files of a project), `start_request` carries `natvis`, `variables_view`; host integration — new fixture function `inspect` and `tests/fixtures/point.natvis`: Rust natvis (`String` → `"fennec"`, `Vec` → `{ len=250 }`), the test natvis (display `(2, 3)`, items `[sum]` = 5 and `x`, `[Raw View]` with `x`/`y`), a pointer `0x… {(2, 3)}` expanding to the pointee, a dangling pointer `0x10 <unreadable memory>` whose fields are `<unreadable memory>`, a 1,500-char string cut to 1,000 + "…", paging of 250 items (100 + more, 100 + more, 53 and no more; `count` capped at 100), the caller frame's locals, a natvis file that cannot be loaded; and in the existing test a not-yet-assigned local is `<optimized away>`. Vitest — `debugLocals.test.ts` (loading row, pages and "Load more", pages of another stop / not following dropped, collapse keeps children, lookup by key, expanded values restored at the next stop, the unavailable keys exist). All checks of the definition of done pass (fmt, clippy `-D warnings`, `cargo test --workspace`, `npm run check`, `npm test` 394 tests, `npm run build`: `DebugPanel` still its own chunk, no ineffective dynamic import).

**`Unreal.natvis` through DbgEng**: not checked on a real Unreal process here (no editor debugged in this ticket): ticket 10 must record, on Powerz, how `FString`, `FName`, `TArray`, `TMap`, `TSharedPtr`, `UObject*` and a `USTRUCT` show. Seen here: the file loads without error, and DbgEng applies `DisplayString`, `Item` and `ArrayItems` (the test natvis and Rust's). Not seen: the constructs `Unreal.natvis` uses for `TMap` / `TSet` (`CustomListItems` over sparse arrays) and `FName` (the name pool), which are the likeliest gaps; an item DbgEng cannot evaluate shows as `<unavailable>`, and `[Raw View]` stays as the fallback.

Left / for later tickets:
- Not checked by hand in the running app (ticket 10): the section's look, stepping with expanded values, the speed of locals on a deep game-thread frame.
- Iterated items are named by position (`[0]`…); a natvis `IndexListItems`/`CustomListItems` name such as a `TMap` key is not used.
- No watch expressions or hover evaluation (non-goals); values are read-only.


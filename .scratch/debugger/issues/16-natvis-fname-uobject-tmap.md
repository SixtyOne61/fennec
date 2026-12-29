# Natvis: FName, UObject and TMap show raw or wrong values

Status: done
Type: bug
Blocked by: 12

Found by ticket 10 (2026-12-29), Powerz DebugGame Editor, `Unreal.natvis` of UE 5.7.4 (loaded without error), `C:\Windows\System32\dbgeng.dll` 10.0.26100.1.

| Type | Shown |
| --- | --- |
| `TArray`, `FText`, `TWeakPtr`, delegates, enums, `USTRUCT` fields | right |
| `FName` | raw (`ComparisonIndex={...} Number=1`): the name cannot be read |
| `UObject*` | raw bases; no object name |
| `TMap` | **wrong**: the `TMapBase` base says `Empty` for a map of 49 |
| `TSparseArray` (elements of `TMap` / `TSet`) | the count is right, the elements are blank |
| `FSoftObjectPath` | blank |
| `FString` | not seen |

`FName` and `UObject` read `GNameBlocksDebug` / `GObjectArrayForDebugVisualizers`, and many of these types use `<Intrinsic>`. Which of the two this DbgEng cannot evaluate is not known.

## Acceptance

- The cause is known, for the globals and for the intrinsics (does a newer DbgEng, from the Debugging Tools, do better?).
- `FName` and the name of a `UObject` can be read; a `TMap` never says `Empty` when it is not, and its pairs show.
- `FString` is checked.

## Answer

Done. Described in `docs/architecture.md` ("Locals"). Checked on UE 5.7.4 (the engine of the ticket) with an empty project of its own, not on Powerz: `dx` on a full dump, then the debug host over DAP.

**Cause.** The globals are fine: `GNameBlocksDebug` and `GObjectArrayForDebugVisualizers` are found unqualified. What DbgEng cannot do is in how `Unreal.natvis` uses them:

- `(FNameEntry&)GNameBlocksDebug[a][b]` takes the byte's *value* for the address (`FNameEntryId`, so `FName`).
- Intrinsics declared in a `<Type>` work, with parameters and across members. Those declared outside of a `<Type>` do not exist for DbgEng (`_GetObjectItem`, `_GetUObject`: `UObjectBase`, `TWeakObjectPtr`).
- `TSet` is claimed by two entries through `<AlternativeType>` (`TSparseSet`, `TCompactSet`): its intrinsics are not found, every condition of `TMapBase` fails, and the last display, `Empty`, is shown.
- `condition ? pointer : array` fails in `TSizedInlineAllocator::_GetData`, so the allocation bits, so the elements of `TSparseArray`.
- DbgEng does not apply the natvis of a base class to a derived one (`UObjectBase` to an actor, `TMapBase` to `TMap`).
- `FSoftObjectPath` has no entry in `Unreal.natvis`; it was blank because its `FName`s were.

**A newer DbgEng does no better**: 10.0.29547.1002 (NuGet `Microsoft.Debugging.Platform.DbgEng`) gives the same results as 10.0.26100.1, `Empty` for a full `TMap` included.

**Fix.**

- `crates/fennec-debug/natvis/unreal-dbgeng.natvis`: Fennec's entries for those types. `host/natvis.rs` puts them in a temporary copy of `Unreal.natvis`, in place of the engine's. A second file does not work: DbgEng refuses one that expands an already expanded type, whatever its `Priority`. If the copy cannot be written or loaded, the engine's file is loaded as it is and the Debug console says that values may be wrong.
- `host/model.rs`: display and items inherited from the nearest base class that has them; items named as their natvis names them; an empty natvis display falls back on the fields.

**Shown now**

| Type | Shown |
| --- | --- |
| `FName` | `"Engine"`, `"Heightmap"_3` |
| `UObject*` | `0x… {(Name="KismetSystemLibrary", Class="Class")}`, for derived classes too |
| `TObjectPtr`, `TWeakObjectPtr` | the same, or `nullptr`, `Not resolved`, `STALE` |
| `TMap` | `Num=4, Max=4`, then `["ProvideActorsSet"] = …`; free slots left out; also over 128 elements |
| `TSet`, `TSparseArray`, `TBitArray` | count and elements |
| `FSoftObjectPath`, `FSoftClassPath` | `"/Script/Engine"."Console"` |
| `FString` | right, as before: its text, `Empty` |

Locals of a frame in 0.03 s, `this` (a `UClass`) with its base classes expanded in 0.1 s.

**Tests**: replacing the entries (unit), the adapted file loads in the real DbgEng and the two files together do not, named items with a free slot (host). The Rust fixture has no base classes nor Unreal types, so inheritance and Fennec's entries themselves are only covered by the check above.

Left:
- Not checked in Fennec's UI, on Powerz, nor on another engine version: an entry whose fields differ there shows no value of its own. Simulated on 5.7.4 by renaming `NumFreeIndices`: `TSet` shows `{...}`, never `Empty`, and the fields stay under `[Raw View]`.
- `TMap` / `TSet` in an engine built with `UE_USE_COMPACT_SET_AS_DEFAULT` (off in 5.7): Fennec's entries are written for the sparse layout; not checked; `{...}` and the fields under `[Raw View]` are expected.
- Other entries of `Unreal.natvis` that use its global intrinsics (packages, Verse, remote ids) still do not evaluate.

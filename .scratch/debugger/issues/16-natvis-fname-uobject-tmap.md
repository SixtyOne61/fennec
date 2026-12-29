# Natvis: FName, UObject and TMap show raw or wrong values

Status: needs-triage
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

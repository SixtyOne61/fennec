# Unreal macro masking

Status: done
Type: task
Blocked by: none

Spec: "Parsing". [ADR-0007](../../../docs/adr/0007-mask-unreal-macros.md).

New crate **`fennec-index`** (workspace member), first module `mask`.

## Acceptance

- `mask(source: &str, extra_macros: &[String]) -> String`: same byte length, same line breaks, so offsets, lines and columns are unchanged.
- Replaced with spaces: `*_API` identifiers; `UCLASS`, `USTRUCT`, `UENUM`, `UINTERFACE`, `UFUNCTION`, `UPROPERTY`, `UDELEGATE`, `UPARAM`, `UMETA` with their balanced parentheses (nested parentheses, strings and comments inside); `GENERATED_BODY()`, `GENERATED_UCLASS_BODY()`, `GENERATED_USTRUCT_BODY()`, `GENERATED_IINTERFACE_BODY()`; `FORCEINLINE`, `FORCEINLINE_DEBUGGABLE`, `FORCENOINLINE`.
- Extra macro names come from the `index` module setting; both the `NAME` and `NAME(...)` forms.
- Nothing inside string literals or comments is touched.
- Tests on excerpts taken from Bastion and SpaceL headers (a `UCLASS` with `UPROPERTY` and `UFUNCTION`, a `USTRUCT`, a `UENUM` with `UMETA`, a class with `*_API`), checking length and line preservation on every case.

# ADR-0007: Mask Unreal macros before tree-sitter parsing

Status: accepted (2026-12-01)

## Context

tree-sitter does not run the preprocessor. Unreal code such as `class MYGAME_API AFoo : public AActor`, `UCLASS()`, `GENERATED_BODY()` or `UPROPERTY(...)` makes the C++ grammar produce error nodes, so Unreal classes and members come out wrong or not at all.

## Decision

Before parsing, replace known Unreal macros with spaces of the same length: `*_API`, `UCLASS/USTRUCT/UENUM/UINTERFACE/UFUNCTION/UPROPERTY/UMETA(...)` (with balanced parentheses), `GENERATED_BODY()`, `GENERATED_UCLASS_BODY()`, and similar. Byte offsets, lines and columns stay unchanged. The list is extendable in the `unreal` module settings.

## Consequences

- Symbol positions map directly to the original file.
- Masking is tested on real excerpts from the author's projects (Bastion, SpaceL).
- Project-specific macros not in the list still degrade parsing until added to the setting.

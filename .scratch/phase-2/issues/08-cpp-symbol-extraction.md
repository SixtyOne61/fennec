# C++ symbol extraction with tree-sitter

Status: done
Type: task
Blocked by: 07

Spec: "Parsing", "Indexed symbols". [ADR-0005](../../../docs/adr/0005-tree-sitter-not-clangd.md).

## Acceptance

- `parse_cpp(source, extra_macros) -> FileSymbols` in `fennec-index` (`tree-sitter` + `tree-sitter-cpp`), masking first.
- `Symbol { name, qualified_name, kind, container, line, column, is_definition }` and `Include { path, line, system }`.
- Kinds: class, struct, union, enum, enum value, namespace, function, method, field, typedef (`typedef` and `using`), macro (`#define`), plus includes. Locals and parameters are not indexed.
- Declarations and definitions are both recorded: `AFoo::Bar` in a `.cpp` gets qualified name `AFoo::Bar` and `is_definition = true`; the one in the `.h` has `is_definition = false`.
- Forward declarations (`class AFoo;`) are not symbols.
- Unreal code works after masking: `class MYGAME_API AFoo : public AActor`, `UPROPERTY` members, `UFUNCTION` methods, `UENUM` values, `GENERATED_BODY()`.
- A syntax error in one place does not lose the rest of the file.
- Tests with real excerpts from Bastion and SpaceL, plus plain C++ (namespaces, templates, nested classes, operators, constructors and destructors).

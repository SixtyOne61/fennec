# C# symbols

Status: done
Type: task
Blocked by: 14

Spec: "2c: C# symbols". [ADR-0005](../../../docs/adr/0005-tree-sitter-not-clangd.md).

## Acceptance

- `parse_csharp(source) -> FileSymbols` in `fennec-index` (`tree-sitter-c-sharp`). Namespaces (block and file-scoped), classes, records, structs, interfaces, enums and their values, delegates, methods, constructors and destructors, properties and indexers, fields, events. Locals, parameters, operators and top-level statements are not indexed. No includes.
- Scopes are joined with `.` (`Acme.Billing.Invoice.Total`). Interface and `abstract` members, and methods without a body, are declarations (`is_definition = false`).
- New kinds `interface` and `property`.
- Every `*.cs` file the exclusions let through is indexed with the C++ files (so `*.Build.cs` and `*.Target.cs` of an Unreal project, and .NET projects; `bin/` and `obj/` are already excluded), on the same threads and with the same watcher. The engine headers stay C++ only.
- Go to definition (F12, Ctrl+click), Ctrl+T and the file outline work on C#: the qualifier is read as `A.B.` in a `.cs` file, the ranking compares scopes whatever their separator, an interface counts as a type, a class beats its constructors.
- Not offered for C#: "who includes" (no includes) and the header/source toggle (nothing to toggle).
- Tests: extraction on `Build.cs` / `Target.cs` shaped files and a .NET service file, byte order mark, syntax error recovery, conditional compilation; ranking with dotted scopes; dotted outline; indexing and watching of `.cs` files; the TypeScript side of the qualifier.
- Measured on the author's projects, RAM and time reported in `docs/performance.md`.

## Done

- `crates/fennec-index/src/csharp.rs` (and `csharp_tests.rs`), `SymbolKind::{Interface, Property}`, `CSHARP_EXTENSIONS`, `is_csharp_file`, `is_indexed_file`; the indexer parses by extension. No schema change: the new kinds are plain strings and `.cs` files simply show up as new files at the next sync.
- `resolve.rs` and `symbol_picker.rs` accept `.` as well as `::`; `identifierAt(line, column, csharp)` and `isCSharp` in `app/src/lib/codeText.ts`; the settings text of the `index` module and the kind labels (en, fr).

## Limits

- No `using` awareness: a name used in a file is ranked by written scope, same file, then project, not by the namespaces the file imports. `invoice.Total` (a variable before the dot) names no scope and falls back to the unqualified ranking.
- Partial classes show one symbol per part. Generated code (`*.g.cs`) is indexed like any other file, up to 4 MB.

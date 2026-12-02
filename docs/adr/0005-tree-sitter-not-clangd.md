# ADR-0005: tree-sitter for code navigation, not clangd

Status: accepted (2026-12-01)

## Context

Phase 2 adds go to definition, go to symbol and "who includes this file" for C++ (Unreal) and later C#. clangd gives exact results but needs a `compile_commands.json` (UBT can generate one) and uses gigabytes of RAM on an Unreal project, which breaks Fennec's lightweight goal.

## Decision

Parse with tree-sitter and resolve names with heuristics (ranking by context, file, includes, project before engine). When the result is ambiguous, show a list of candidates instead of guessing.

## Consequences

- No toolchain configuration, fast indexing, low memory.
- Results are "best effort": macros, overloads and templates are not resolved. Unreal macros need a masking pass ([ADR-0007](0007-mask-unreal-macros.md)).
- No "find all references": tree-sitter would do no better than text search.
- clangd may come back later as an optional module, outside Phase 2.

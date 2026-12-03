# Chunks and vector store

Status: done
Type: task
Blocked by: 02

Spec: "What is embedded", "Storage". [ADR-0009](../../../docs/adr/0009-int8-vectors-in-sqlite.md).

## Acceptance

- **Index schema change first**: `fennec-index` stores only the start line of a symbol. Add its end line (end of the body, or of the declaration) to the extraction and the `symbols` table, and bump the schema version (the index rebuilds). Chunking uses it; no brace matching in `fennec-ai`.
- Chunking from the index: one chunk per symbol with a body or a leading comment (class, struct, interface, enum, function, method, property, macro...); text = scope + signature + leading comment + body, capped at 2,048 tokens, the server's physical batch (count with the server's `/tokenize` or a safe character estimate: ticket 01 found 2,000 characters can exceed 1,024 tokens). Document prompt `title: {title} | text: {chunk}`, query prompt `task: code retrieval | query: {query}` (ticket 01); try the qualified name and the file name as title against `none` on the ticket 01 queries. Fields and bodyless declarations are folded into their class chunk rather than embedded alone.
- Non-code text files (`.ini`, `.json`, `.md`, `.txt`, `.uplugin`, `.uproject`, list kept in one place): windows of N lines with overlap (values from ticket 01). Project files only, same exclusions as the index, never engine headers.
- Store: `%LOCALAPPDATA%\Fennec\ai\vectors\<hash of project path>.db`, SQLite. Per chunk: file, line range, symbol name and kind (or "window"), text hash, its block and position. Vectors: 768 int8 values per chunk with a per-vector scale, stored in blocks of 1,024 chunks per row (ticket 01: one row per vector scans 300,000 vectors in 155 ms, blocks in 92 ms). A meta table holds the schema version, model id and dimension count: any mismatch deletes and rebuilds.
- Search: given a query vector, scan every row in batches (never the whole store in memory), keep the top 50 by dot product, return locations and names.
- Tests: chunking on Phase 2 C++ and C# fixtures and a `.ini`, quantization round-trip, top-k on a synthetic store, rebuild on model change; a bench (not a unit test) scanning 100,000 chunks of 768 d in < 100 ms.

## Answer

Done on 2026-12-03.

- **Index**: `Symbol::end_line` is computed from the syntax tree. The parser climbs from the name to the outermost node below a declaration list, so `template` lines and bodies are included. It is stored in `symbols.end_line`, and the index schema is now v3, so indexes rebuild on first open. Tests cover C++ (template, class, in-class declaration, field, out-of-class definition) and C#.
- **Chunking** (`fennec_ai::chunks`):
  - Classes, structs, unions, interfaces and enums always get a chunk. Their members' declarations stay in it, and the bodies of members that have their own chunk are reduced to their first line plus `…`.
  - Functions, methods, properties and macros get a chunk when they span several lines or carry a comment; typedefs only when commented. Fields, enum values, namespaces and bodyless declarations do not.
  - The chunk starts at the preamble above the name: comments, `UFUNCTION(...)`-style macros, `template` lines and C# attributes.
  - Text is `{kind} {qualified name}\n{file}\n{code}`, capped at 2,800 characters at a line end.
  - Text files (`TEXT_EXTENSIONS`) are cut into windows of 40 lines with 10 shared, up to 512 KB per file.
  - The hash is over the whole prompted input, so a prompt change re-embeds.
- **Cap measured**: on Powerz the 40 longest chunks (3,000 characters at the time) were 712 to 971 tokens, at 3.1 characters per token or more. The cap is 2,800 so that the worst ratio seen in ticket 01 (1.44) still stays under 2,048 tokens.
- **Title** tried on the ticket 01 Powerz chunks and queries, 768 int8:

  | Title | hit@10 | MRR@10 |
  | --- | --- | --- |
  | `none` | 0.81 | 0.570 |
  | qualified name | 0.81 | 0.561 |
  | file name | 0.81 | 0.568 |

  No gain, so the title stays `none`: the qualified name and the path are already in the text. Side measure: 131 chunks/s with `--parallel 2 -ub 2048`.
- **Chunks on Powerz** (`Source`, `Plugins`, `Config`, a plain walk): 53,712 chunks.
  - Kinds: 38,766 methods, 5,137 classes, 3,796 functions, 2,542 structs, 2,595 windows.
  - Size: median 551 characters, 8 % capped.
  - Time: 14 s in one thread, parsing included.
- **Store** (`fennec_ai::vectors`):
  - One SQLite file per project in `ai\vectors\<path hash>.db`, holding `meta` (schema, model, dims), `chunks`, `blocks` (1,024 slots: scales `f32` and data `i8`) and `free`. A mismatch or an unreadable file deletes and rebuilds the store.
  - `insert` fills free slots first and writes each touched block once per call. Callers should pass many chunks, for example a block's worth.
  - `remove` marks slots free (negative scale) and `remove_file` drops a file's chunks.
  - `search` scans block by block and keeps the top 50.
- **Bench**: `cargo run --release -p fennec-ai --example scan_bench` scans 100,000 chunks in 59 ms median (target 100 ms), 91 MB on disk.
- **Left to ticket 06**: the file list and exclusions come from `fennec-files` and the index (the chunker works per file), and an HTTP 500 "too large" from the server must still be handled by splitting the batch.

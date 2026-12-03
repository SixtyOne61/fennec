# Chunks and vector store

Status: ready-for-agent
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

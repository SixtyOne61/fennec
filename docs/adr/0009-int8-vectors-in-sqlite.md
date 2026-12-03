# ADR-0009: Semantic search vectors stored as int8 in SQLite, searched exhaustively

Status: accepted (2026-12-03), revised after the ticket 01 benchmark the same day

## Context

Semantic search embeds every symbol of a project. On Powerz that is 64,022 chunks (149,939 symbols); larger projects may reach a few hundred thousand. The embedding model (embeddinggemma-2) gives 768 float32 dimensions: 3 KB per chunk, 197 MB for Powerz, too much for Fennec's memory budget (< 250 MB with an indexed Unreal project) if loaded. Vector stores (ANN indexes like HNSW, `sqlite-vec`, external databases) add memory, dependencies or build time.

## Decision

- **Quantize each vector to int8** with a per-vector scale, keeping all **768 dimensions**: 768 bytes per chunk, 49 MB for Powerz. The ticket 01 benchmark found int8 costs no quality, while truncating to 512 or 256 dimensions (Matryoshka) loses French queries.
- Store them in a **separate SQLite file per project** (`%LOCALAPPDATA%\Fennec\ai\vectors\<hash>.db`, `rusqlite` already in use, see [ADR-0006](0006-sqlite-index-cache.md)), **in blocks of 1,024 vectors per row**, next to a chunk table (location, symbol, text hash, block and position).
- Search is an **exhaustive scan from disk** for each query: dot product over every vector, keep the top 50. No ANN index, no vectors kept in memory.

## Consequences

- Fennec's memory does not grow with the project size; the vectors are a cache, safe to delete.
- Measured (ticket 01): one row per vector scans 300,000 vectors of 256 bytes in 155 ms, blocks of 1,024 in 92 ms. Powerz at 768 bytes is about 60 ms, plus about 10 ms to embed the query: within the 150 ms target for a query sent on Enter.
- Measured in Fennec (ticket 05, `scan_bench` example): 100,000 chunks scanned in 59 ms median, 91 MB on disk with the chunk table. Freed slots (deleted chunks) stay in their block, marked by a negative scale, and are reused by the next insert.
- Scan time grows linearly: about 150,000 chunks fit in 100 ms. Beyond that, truncating to 512 dimensions (MRL) or an ANN index can be added later without changing the chunk table.
- Changing the embedding model or the dimension count invalidates all vectors: the meta table stores both, and a mismatch triggers a rebuild.

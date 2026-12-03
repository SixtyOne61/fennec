# Embedding model and llama-server benchmark

Status: done
Type: research
Blocked by: none

Spec: "3a: Semantic search", "Runtime". [ADR-0008](../../../docs/adr/0008-local-llama-server-process.md), [ADR-0009](../../../docs/adr/0009-int8-vectors-in-sqlite.md).

## Question

Does Qwen3-Embedding-0.6B (Q8 GGUF), run by a pinned `llama-server` Vulkan build, give good enough semantic search on Powerz once truncated to 256 dimensions and quantized to int8?

## Acceptance

- Pick the llama.cpp release to pin (Windows x64 Vulkan zip): URL, SHA-256, size. Check `--embedding` with Qwen3-Embedding (pooling, query instruction prefix, max context) and how GPU layers are set (`-ngl`, or an automatic fit option if the pinned release has one).
- Pick the GGUF file to pin: URL (Hugging Face), SHA-256, size.
- Benchmark on Powerz with a throwaway script (not shipped): about 20 queries, half in French, half in English (e.g. "où on gère le respawn du joueur", "save game serialization"), with the expected symbols noted by hand. Compare recall@10 for 1024 float32, 256 float32 and 256 int8. Also try one smaller alternative (a ~100-300 MB code model) for reference.
- Measure: embedding throughput (chunks/s) with the GPU free, with the Unreal editor open, and on the CPU only; load time; RAM and VRAM of `llama-server`; time of a query (embedding plus a scan of 300,000 int8 vectors).
- Result written under `## Answer` below and in `docs/performance.md`; spec and ADR-0009 updated if the choice changes.

## Answer

Measured on 2026-12-03 on the author's workstation (RTX 4060 Ti 8 GB, i7-12700KF, 32 GB), Powerz index (149,939 symbols), with throwaway scripts (not in the repo).

### Decision

- **Model: embeddinggemma-2 Q8_0, not Qwen3-Embedding-0.6B.** Better results, half the size, faster, less VRAM, Apache 2.0, trained for truncation (MRL) and with a code retrieval prompt.
  - URL: `https://huggingface.co/ggml-org/embeddinggemma-2-GGUF/resolve/main/embeddinggemma-2-Q8_0.gguf`
  - SHA-256 `2188ac1deca4b77dffefd603c2776a9d76d9d74ec01841392982ebb840b09135`, 309,855,456 bytes.
  - Prompts: query `task: code retrieval | query: {query}`, document `title: {title} | text: {code}` (`none` as title in the benchmark; ticket 05 may try the qualified name or the file name). Mean pooling, L2-normalized by the server.
- **Vectors: 768 dimensions (full), int8.** int8 costs nothing at any size. Truncation does: 512 d loses 2 queries in French, 256 d loses 4. At 768 bytes per chunk, Powerz (64,022 chunks) is 49 MB.
- **Binary: llama.cpp `b12774`** (= release v1.1.0, 2026-11-26), `llama-b12774-bin-win-vulkan-x64.zip`
  - URL: `https://github.com/ggml-org/llama.cpp/releases/download/b12774/llama-b12774-bin-win-vulkan-x64.zip`
  - SHA-256 `d29a16265d26ef7598209caaf1a544cbfa6abe2858c24b0ce4ae6bff87a76f22`, 39,160,850 bytes.
  - It also holds the CPU backends (`ggml-cpu-*.dll`, picked by CPU at runtime): CPU fallback needs no other download.

### llama-server findings (for ticket 04)

- **GPU placement is built in**: `--fit on` (the default) with `--fit-target <MiB>` fits the model and context in the free device memory at launch and keeps that margin. Fennec passes `--fit-target {vram_margin_mb}` and does **not** set `-ngl` (setting it disables the fit). No DXGI code needed.
- Without a key the server logs `security: no API key is set and CORS allows all origins`: the random key is needed. Pass it with `--api-key-file` (not `--api-key`), so it does not show in the process command line.
- Settings: `--embedding --pooling mean --parallel 2 -b 2048 -ub 2048 -c 4096`. Throughput barely depends on `--parallel` (70 chunks/s for Qwen3 at 1, 2, 4 or 16 slots), but VRAM does (Qwen3: 0.9 GB at 1 slot, 4.8 GB at 16). An input longer than the physical batch fails the whole request with HTTP 500 (`input (1386 tokens) is too large to process`): chunks must be capped in tokens (the 2,000 character cap was not enough for embeddinggemma-2; cap at 2,048 tokens, or tokenize with `/tokenize`), and one bad input must not fail a batch silently.

### Index finding (for ticket 05)

The index stores only the start line of a symbol (`symbols.line`), not its end. Chunking needs the body range: add an end line to the `fennec-index` schema (schema version bump, rebuild). The benchmark found bodies by brace matching, which ticket 05 must not do.

### Quality

21 queries (11 French, 10 English) written as paraphrases (no symbol names), each with the expected symbols noted by hand. 64,022 chunks: one per definition of a method, function, class, struct, enum or macro, text = kind + qualified name + path + leading comment + body, 80 lines and 2,000 characters max. "hit@10": share of queries with an expected symbol in the top 10. With 21 queries one query is 5 points: read differences of one query as noise. Several misses are relevant answers outside the expected set (`RestartPlayer` for respawn, `MiniGamesHighscores` for the leaderboard, the LFG subsystem for groups), so absolute numbers are pessimistic.

| Model (size) | Vectors | hit@10 | MRR@10 | French | English |
| --- | --- | --- | --- | --- | --- |
| **embeddinggemma-2** (310 MB) | **768 int8** | **0.81** | **0.57** | **0.82** | 0.80 |
| embeddinggemma-2 | 512 int8 | 0.76 | 0.52 | 0.73 | 0.80 |
| embeddinggemma-2 | 256 int8 | 0.71 | 0.50 | 0.64 | 0.80 |
| Qwen3-Embedding-0.6B (639 MB) | 1024 f32 or int8 | 0.76 | 0.46 | 0.73 | 0.80 |
| Qwen3-Embedding-0.6B | 512 int8 | 0.76 | 0.47 | 0.64 | 0.90 |
| Qwen3-Embedding-0.6B | 256 int8 | 0.67 | 0.39 | 0.55 | 0.80 |
| jina-embeddings-v2-base-code (173 MB) | 768 int8 | 0.38 | 0.21 | 0.09 | 0.70 |

jina (English only) confirms a multilingual model is required.

### Speed and memory

| Model | Where | Chunks/s | Query | Load | Server RAM | VRAM |
| --- | --- | --- | --- | --- | --- | --- |
| embeddinggemma-2 | GPU, Unreal editor open (full Powerz pass) | 104 | 8-28 ms | 2.4 s | 547 MB | 1.0 GB |
| embeddinggemma-2 | GPU, Unreal editor open (1,500 chunks) | 88 | 9.5 ms | 1.6 s | 441 MB | 0.6 GB |
| embeddinggemma-2 | CPU only, editor open | 17 | 46 ms | 1.4 s | 454 MB | 0.3 GB |
| Qwen3-Embedding-0.6B | GPU, editor closed (1,500 chunks) | 72 | 9 ms | 2.0 s | 791 MB | 1.4 GB |
| Qwen3-Embedding-0.6B | GPU, editor open (1,500 chunks) | 51 | 12 ms | 1.6 s | 813 MB | 1.2 GB |
| Qwen3-Embedding-0.6B | CPU only | 8 | 100 ms | 2.4 s | 2.5 GB | - |

First pass on Powerz with embeddinggemma-2: about 10 to 12 minutes on the GPU with the editor open, about an hour on the CPU only. VRAM is the rise of total GPU memory while the server is loaded (`nvidia-smi` gives no per-process figure under WDDM). The editor was idle (open on Powerz, 12.6 GB RAM, GPU 42 % busy), not in Play.

### Search scan (for ADR-0009 and ticket 05)

300,000 random int8 vectors of 256 bytes in SQLite, read with `rusqlite` and scored in Rust (release build, no `target-cpu`), top 50 kept:

| Layout | Scan |
| --- | --- |
| one row per vector | 155 ms |
| blocks of 1,024 vectors per row | 92 ms (77 ms with AVX2) |

Store vectors in blocks (one blob per block of chunks), not one row per chunk. Same bytes as 300,000 x 256: about 100,000 chunks at 768 d. Powerz (64,022 x 768 = 49 MB) scans in about 60 ms, plus about 10 ms for the query embedding: within the 150 ms target.

# 3a measures and documentation

Status: done
Type: task
Blocked by: 07

Spec: "Performance targets" (3a).

## Acceptance

- `scripts/measure-perf.ps1` gains the 3a measures. `docs/performance.md` reports, on Powerz: search time (target < 150 ms with the model loaded), first pass duration (GPU free and Unreal editor open), model load time, `llama-server` RAM and VRAM, and Fennec idle RAM with AI on and the model unloaded (target unchanged, < 250 MB).
- `GLOSSARY.md`: Chunk, Embedding, Vectors, Semantic search, Idle unload, VRAM margin, and `ai` in the Module examples.
- `docs/architecture.md`: the `fennec-ai` crate and the `llama-server` processes.
- README: Features and Roadmap updated (3a done, in daily validation before v0.7).
- v0.7 itself is released by the author with the `release` skill after daily validation.

## Answer

Agent part done on 2026-12-04; two measures are left to the author (below).

- **`scripts/measure-perf.ps1 -Semantic -SemanticProject <project> [-AiDir <folder>]`**: runs the `prepare_bench` example (index, first pass, pass with nothing to embed, model stopped, memory kept) and `search_bench` (first query with the model load, then 12 queries), both printing a `JSON` line, while following `llama-server` (peak working set, peak dedicated GPU memory from the Windows GPU counters, read every 5 s: reading them every 0.5 s slowed the measured run by 20 % and doubled the query time). Prints a row for `docs/performance.md`.
- **`docs/performance.md`**, section "Semantic search (phase 3a)", Powerz, GPU free: first pass 61,283 chunks in 11.6 min (88 chunks/s), search 68 ms median (target 150 ms), first query with model load 2.0 s, `llama-server` 692 MB RAM and 546 MB VRAM, Fennec keeps about 20 MB more with the model unloaded, 64 MB of vectors, 22 s for a pass with nothing to embed.
- **`GLOSSARY.md`**: Local AI, Chunk, Embedding, Vectors, Semantic search, Idle unload, VRAM margin, and `ai` in the Module examples.
- **`docs/architecture.md`**: the `fennec-ai` crate in the crate list, a "Local AI" key idea (downloads, `llama-server` processes, pipeline, store, search) and its folder in "Data on disk".
- **README**: a Features entry for semantic search (v0.7) and the roadmap split into 3a (done, in daily validation before v0.7) and 3b.

### Left to the author

- **First pass with the Unreal editor open**: `./scripts/measure-perf.ps1 -Semantic -SemanticProject <Powerz>` with the editor open on Powerz, then add the row to `docs/performance.md`.
- **Whole-app idle RAM with AI on and the model unloaded** (target < 250 MB): turn the `ai` module on (it downloads the model, about 350 MB), open Powerz, let the model unload (5 min idle, or `idle_unload_minutes` lower), then `./scripts/measure-perf.ps1 -Exe target/release/fennec.exe -Open <Powerz> -IdleSeconds 15`. Not done by the agent: it needs the author's settings changed and the model installed in their `%LOCALAPPDATA%`. The component measure (about 20 MB kept by the pipeline) suggests about 190 MB against the 172 MB reading of v0.5.1.
- Then v0.7 with the `release` skill after daily validation.

## Closed

2026-12-05: the whole-app idle RAM was measured in phase 3 ticket 13 (105.2 MB). The first pass with the Unreal editor open moves to phase 4 ticket 14.

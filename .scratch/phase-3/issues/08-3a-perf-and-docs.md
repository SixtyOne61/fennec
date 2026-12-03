# 3a measures and documentation

Status: ready-for-agent
Type: task
Blocked by: 07

Spec: "Performance targets" (3a).

## Acceptance

- `scripts/measure-perf.ps1` gains the 3a measures. `docs/performance.md` reports, on Powerz: search time (target < 150 ms with the model loaded), first pass duration (GPU free and Unreal editor open), model load time, `llama-server` RAM and VRAM, and Fennec idle RAM with AI on and the model unloaded (target unchanged, < 250 MB).
- `GLOSSARY.md`: Chunk, Embedding, Vectors, Semantic search, Idle unload, VRAM margin, and `ai` in the Module examples.
- `docs/architecture.md`: the `fennec-ai` crate and the `llama-server` processes.
- README: Features and Roadmap updated (3a done, in daily validation before v0.7).
- v0.7 itself is released by the author with the `release` skill after daily validation.

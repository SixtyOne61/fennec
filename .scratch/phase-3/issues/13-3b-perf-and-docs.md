# 3b measures and documentation

Status: ready-for-human
Type: task
Blocked by: 12

Spec: "Performance targets" (3b). Written ahead; reviewed when 3a ships.

## Acceptance

- `scripts/measure-perf.ps1` gains the 3b measures (`-Explain`, same method as 3a: a bench example, `llama-server` followed with the GPU counters every 5 s).
- `docs/performance.md`: time to first token, tokens/s, load time, peak RAM and VRAM of the LLM, with and without the Unreal editor open (the editor-open runs are left to the author, as in 08); Fennec idle RAM unchanged (< 250 MB).
- `GLOSSARY.md` (Explanation, Custom endpoint), `docs/architecture.md`, README Features and Roadmap (Phase 3 done, in daily validation before v0.8).
- v0.8 is released by the author with the `release` skill after daily validation.

## Answer

Agent part done on 2026-12-04; the whole-app idle measure and the release are left to the author (below).

- **`scripts/measure-perf.ps1 -Explain -ExplainProject <project> [-AiDir <folder>]`**: runs the new `explain_bench` example of `fennec-ai` (index, model load through `ModelServer::llm`, then 8 answers in French through `Explainer`: 4 symbols picked in the index among common Unreal overrides, their first two files, a compiler error and a linker error made up at their location; no project code in the repo, answers not printed) and follows its `llama-server` (peak working set, GPU counters every 5 s). The script now follows only the `llama-server` processes started by the example, so a Fennec running meanwhile (with its own models) no longer skews the peaks; `-Semantic` gets the same fix.
- **`docs/performance.md`**, section "Explanations (phase 3b)", Powerz: GPU free, load 2.4 s, first token 185 ms median (1.6 s for a file cut at the budget), 86 tokens/s median; Unreal editor open (idle), load 4.2 s, first token 284 ms (2.1 s), 65 tokens/s. `llama-server` 3.5 GB RAM and 3.9 GB VRAM in both (all layers on the GPU); Fennec keeps about 1 MB once the model is unloaded.
- **`GLOSSARY.md`**: Explanation, Custom endpoint.
- **`docs/architecture.md`**: explanations in the `fennec-ai` line and an "Explanations" key idea (the `Llm` role, the context builders, the prompts, the stream and its cancel, the custom endpoint, the panel and its entry points).
- **README**: a Features entry for explanations (v0.8); roadmap 3a "Done (v0.7)", 3b "Done, in daily validation before v0.8".

### Left to the author

- **Whole-app idle RAM with AI on and both models unloaded** (target < 250 MB): `./scripts/measure-perf.ps1 -Exe target/release/fennec.exe -Open <Powerz> -IdleSeconds 15` with the `ai` module and both options on, after the idle unload. Still open from 08 too; the explanations add about 1 MB to it.
- Then v0.8 with the `release` skill after daily validation.

## Comments

2026-12-04, triage: ready once 12 is resolved. Added the script work, which 08 showed is part of the ticket, and the author-only editor-open measures.

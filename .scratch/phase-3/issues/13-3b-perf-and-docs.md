# 3b measures and documentation

Status: ready-for-agent
Type: task
Blocked by: 12

Spec: "Performance targets" (3b). Written ahead; reviewed when 3a ships.

## Acceptance

- `scripts/measure-perf.ps1` gains the 3b measures (`-Explain`, same method as 3a: a bench example, `llama-server` followed with the GPU counters every 5 s).
- `docs/performance.md`: time to first token, tokens/s, load time, peak RAM and VRAM of the LLM, with and without the Unreal editor open (the editor-open runs are left to the author, as in 08); Fennec idle RAM unchanged (< 250 MB).
- `GLOSSARY.md` (Explanation, Custom endpoint), `docs/architecture.md`, README Features and Roadmap (Phase 3 done, in daily validation before v0.8).
- v0.8 is released by the author with the `release` skill after daily validation.

## Comments

2026-12-04, triage: ready once 12 is resolved. Added the script work, which 08 showed is part of the ticket, and the author-only editor-open measures.

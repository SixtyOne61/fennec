# Measures and docs of Phase 4

Status: done
Type: task
Blocked by: 01, 02, 03, 04, 05, 06, 07, 08, 09, 10, 11, 12, 13

On the author's workstation, with Powerz and the Unreal editor, as phases 2 and 3 did.

## Acceptance

- Powerz reopen with an up-to-date index (`measure-perf.ps1 -Index`, then the whole app): before 38 s, after ticket 04.
- Text search on Powerz after ticket 08 (`text_search` example): first result and total, against 2.7 s.
- Semantic pass with nothing to embed on Powerz after ticket 08, against 22 s.
- Whole-app idle RAM (Powerz open, indexed, AI on, models unloaded), against 105 MB; idle CPU wake-ups per second of the Fennec process after ticket 05 (e.g. Process Explorer context switches delta), against before.
- `llama-server` LLM: private bytes next to the working set, to check how much of the 3.5 GB is the mapped model file.
- Benchmark one or two lighter LLMs (1.5 to 2B class, about 1 GB) against Qwen3-4B on the ticket 09 (phase 3) questions, for an optional "light" model on 8 GB GPUs; decide whether to add it (Phase 5).
- Semantic first pass on Powerz with the Unreal editor open (moved from phase 3 ticket 08): `./scripts/measure-perf.ps1 -Semantic -SemanticProject <Powerz>`.
- Results in `docs/performance.md`, README table refreshed.

## Comments

- 2026-12-08: closed by the author.

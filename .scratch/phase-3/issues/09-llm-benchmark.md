# LLM benchmark: small MoE on CPU against dense Qwen3-4B

Status: done
Type: research
Blocked by: none (3a shipped in v0.7.0; the open items of 08 are the author's measures and do not gate this)

Spec: "3b: Explanations", "Model". Written ahead; reviewed when 3a ships, against what 3a actually built.

## Question

Which single LLM gives the best explanations in French on Powerz code while the Unreal editor is open and using the GPU?

## Acceptance

- Candidates: a small MoE with its experts on the CPU (LFM2-8B-A1B, Granite-4.0-H-Tiny, or a newer equivalent available then) and dense Qwen3-4B Q4_K_M placed by the ticket 04 GPU logic. Thinking mode off. Check the pinned `llama-server` (b12774, Vulkan) runs them, and whether `--fit on` alone keeps the experts on the CPU or `--n-cpu-moe` / `--override-tensor` is needed (the runtime never sets `-ngl`, ticket 04). Upgrade the pin only if a candidate needs it, and say so (the embedding model must be re-checked then).
- Benchmark as in ticket 01: a throwaway example under `crates/fennec-ai/examples/`, driven by the 3a runtime (`ModelServer`, fit target from the VRAM margin), not a hand-launched server, so the numbers match what Fennec will do.
- About 15 tasks on Powerz: explain a symbol, a file, a UBT/MSBuild error and an Unreal log error, with a draft of the ticket 10 prompts. The agent runs the tasks and measures, then stops: the author rates the answers (blind, model names hidden) (correct, useful, readable French).
- Measure for each: time to first token, tokens/s, load time, peak RAM and VRAM, with the GPU free and with the Unreal editor open.
- Result under `## Answer`: the chosen model with its URL, SHA-256 and size, added to `assets.rs` (`ASSETS`, `needed_by: [Explanations]`); spec updated; an ADR if the choice is not obvious from the numbers.

## Answer

Measured on 2026-12-04 on the author's workstation (RTX 4060 Ti 8 GB, 32 GB), pinned `llama-server` b12774, with a throwaway harness (not in the repo) that launches the server with the runtime's flags (`--fit on --fit-target 1536`, no `-ngl`, key file, `-lv 4`) plus `--parallel 1 -c 10240 --reasoning off --cache-ram 0`. The answers contain Powerz code, so they are not kept in the repo.

### Decision

- **Qwen3-4B-Instruct-2507, Q4_K_M** (Apache 2.0): `https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/main/Qwen3-4B-Instruct-2507-Q4_K_M.gguf`, SHA-256 `3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597`, 2,497,281,120 bytes. Added to `crates/fennec-ai/src/assets.rs` as `LLM_MODEL` (`needed_by: [Explanations]`). The test of `needed` is updated.
- Why this one over Qwen3.5-4B (a tie on quality): 38 % faster with the editor open (72 against 52 tokens/s), non-thinking by design (Qwen3.5 relies on a flag), same size class. Qwen3.5-4B is the fallback: slightly better French and logs, less RAM and VRAM (3.1 GB and 3.3 GB).
- The pinned `llama-server` runs all candidates: no pin upgrade.

### Candidates

15 tasks on Powerz (5 symbols, 3 files, 4 UBT/MSBuild/UHT/linker errors, 3 Unreal log errors), context built as in the spec (body or file start or 40 lines around the error, plus declarations found through the index), French answers, 8k token budget. The author rated 60 answers blind (0 to 3: exact, useful, French).

| Model | Exact | Useful | French | Exact+useful (/6) |
| --- | --- | --- | --- | --- |
| Qwen3.5-4B | 1.67 | 1.60 | 2.20 | 3.27 |
| **Qwen3-4B-Instruct-2507** | 1.80 | 1.40 | 1.93 | 3.20 |
| Granite-4.0-H-Tiny | 1.33 | 0.67 | 2.00 | 2.00 |
| LFM2-8B-A1B | 0.80 | 0.53 | 1.73 | 1.33 |

The MoE models invent bugs and APIs. **LFM2.5-8B-A1B was dropped**: it is a reasoning model that cannot be switched off (it spent 698 of 700 tokens thinking, with no answer). **LFM2-8B-A1B has the LFM 1.0 licence** (commercial limit), another reason against it.

### Speed and memory (median over the 15 tasks)

| Model | Placement | Editor | Load | First token | Tokens/s | RAM peak | VRAM rise |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Qwen3-4B-Instruct-2507 | `--fit` (37/37 layers on GPU) | closed | 3.4 s | 0.27 s | 86 | 3.5 GB | 4.0 GB |
| Qwen3-4B-Instruct-2507 | `--fit` | open | 4.3 s | 0.33 s | 72 | 3.5 GB | 4.2 GB |
| Qwen3.5-4B | `--fit` | closed / open | 3.2 / 3.8 s | 0.41 / 0.56 s | 76 / 52 | 3.1 GB | 3.2 / 3.3 GB |
| Granite-4.0-H-Tiny | `--fit` | closed / open | 5.8 / 4.6 s | 0.37 / 0.40 s | 161 / 137 | 4.5 GB | 4.5 / 4.4 GB |
| Granite-4.0-H-Tiny | `--cpu-moe` | closed / open | 1.4 s | 2.5 / 2.8 s | 36 | 4.4 GB | 1.4 / 1.3 GB |
| LFM2-8B-A1B | `--fit` | closed / open | 3.9 / 5.2 s | 0.44 / 0.54 s | 56 / 46 | 5.9 GB | 4.3 / 4.4 GB |
| LFM2-8B-A1B | `--cpu-moe` | closed / open | 1.2 / 1.8 s | 2.2 / 2.6 s | 46 / 40 | 5.1 GB | 0.7 / 1.6 GB |

Prompt processing: about 4,900 tokens/s for the chosen model (a 5,000-token file prompt gives a first token in 1.1 s).

### Findings for tickets 10 to 13

- `--fit on` alone is enough: with the editor idle on Powerz, 7.2 GB of VRAM were free and the fit put every layer on the GPU for every model, MoE included. `--cpu-moe` is the only way to get the "almost no VRAM" MoE profile, and it costs about 5 times the first-token time. The fit under VRAM pressure (editor in Play) was **not** measured.
- **LLM flags**: add `--cache-ram 0` (default is an 8 GB prompt cache in RAM: peak RAM was 7.3 GB, against 3.5 GB with it off), `--reasoning off`, `--parallel 1`, `-c 10240` (8k budget plus the answer), `cache_prompt: false` is not needed since no history is kept. `-ngl` is still never set.
- First request after load costs about 1 s at most (Vulkan pipelines), so no warm-up request is needed.
- **Prompt lessons**: small models hallucinate on errors whose cause is not in the code (Blueprint "Accessed None", missing packages) and invent "risks" for plain code. The ticket 10 prompts must say: rely only on the code shown, say what is missing instead of guessing, never fix a Blueprint log with C++, and give a short answer (about 200 words, the draft used 350 to 450 tokens). The panel (ticket 11) should say that an answer may be wrong.
- Constant answer length (about 400 tokens) means about 5 s per answer at 72 tokens/s.


## Comments

2026-12-04, triage against 3a (v0.7.0):
- Unblocked: only the author's two measures of 08 remain, and they do not matter here.
- Agent part: setup, runs and measures. Author part: rating. The ticket stops at the rating, as ticket 01 did.
- `--fit on` is how 3a places layers; whether it also handles MoE experts on this build is the first thing to check.

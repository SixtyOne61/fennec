# LLM benchmark: small MoE on CPU against dense Qwen3-4B

Status: needs-triage
Type: research
Blocked by: 08

Spec: "3b: Explanations", "Model". Written ahead; reviewed when 3a ships, against what 3a actually built.

## Question

Which single LLM gives the best explanations in French on Powerz code while the Unreal editor is open and using the GPU?

## Acceptance

- Candidates: a small MoE with its experts on the CPU (LFM2-8B-A1B, Granite-4.0-H-Tiny, or a newer equivalent available then) and dense Qwen3-4B Q4_K_M placed by the ticket 04 GPU logic. Thinking mode off. Check the pinned `llama-server` runs them (upgrade the pin if needed) and how experts are kept on the CPU.
- About 15 tasks on Powerz: explain a symbol, a file, a UBT/MSBuild error and an Unreal log error, with a draft of the ticket 10 prompts. The author rates the answers (correct, useful, readable French).
- Measure for each: time to first token, tokens/s, load time, peak RAM and VRAM, with the GPU free and with the Unreal editor open.
- Result under `## Answer`: the chosen model with its URL, SHA-256 and size, added to the ticket 03 manifest; spec updated.

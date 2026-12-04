# Explanations backend: prompts, context from the index, streaming

Status: ready-for-agent
Type: task
Blocked by: none (09 done)

Spec: "What can be explained", "Model" (3b). Written ahead; reviewed when 3a ships.

## Acceptance

- The `explanations` option becomes visible (it is hidden by `module.rs` today, and the test `explanations_are_hidden_until_3b` is updated); checking it downloads the LLM (ticket 03: the model joins `ASSETS`, `llama-server` is already there). The runtime of ticket 04 gets `Role::Llm` (flags from ticket 09) with its own process, sharing the single `idle_unload_minutes` setting (spec: one idle delay).
- Custom endpoint setting (OpenAI-compatible; `localhost`, `127.0.0.1` or `::1` only, anything else refused): when set, no LLM is downloaded or launched, and `Feature::Explanations` needs no asset (so `llama-server` is not kept for it if semantic search is off). The runtime hands out an `Endpoint` for the custom URL without launching anything; the API key is optional. Explanations only: semantic search always uses the pinned embedding model.
- Context builders, within an 8k token budget:
  - symbol: its body plus the declarations of the types and functions it uses, through the index;
  - file: its outline plus the start of the file;
  - error: the message, about 40 lines around its location, plus the declarations of the symbols it names.
- Prompts ask for an answer in the UI language (fr or en) and for `file:line` references in a parseable form. Thinking off.
- Streaming is new: `ModelServer::post` returns one whole JSON value. Add a streaming chat call (SSE, `stream: true`) that works for both the launched server and the custom endpoint; tokens go to the frontend as Tauri events; cancel closes the connection and stops generation at once, and does not count as an error.
- Tests: context builders on fixtures (budget respected, declarations found), endpoint validation, streaming and cancel with the fake server of ticket 04 (extend `fake_llama_server` with a chat stream), an endpoint set with the option off, no asset needed with an endpoint.

## Comments

2026-12-04, triage against 3a:
- Ready once 09 is resolved (it needs the model and its flags).
- Fixed a conflict with the spec: "its own idle delay" became the shared `idle_unload_minutes`.
- 3a gaps found: no streaming in the runtime, `Role` has only `Embeddings`, the installer ties `Explanations` to `llama-server` even for a custom endpoint, and the option is hidden. All folded into the acceptance above.

2026-12-04, ticket 09 resolved: the model is Qwen3-4B-Instruct-2507 (`LLM_MODEL` is already in `assets.rs`). Unblocked.
- Flags of `Role::Llm`: `--parallel 1 -c 10240 --reasoning off --cache-ram 0` (the last one halves the RAM), plus the common ones; `-ngl` never set.
- Prompts: follow the "Prompt lessons" of ticket 09 (rely only on the shown code, say what is missing, short answer, no C++ fix for Blueprint logs).
- Test context builders against the 15 tasks' shapes: a body with declarations (about 6 KB), a file (about 13 KB for a 326-line file), an error with 40 lines around it.

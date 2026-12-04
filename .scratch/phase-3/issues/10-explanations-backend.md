# Explanations backend: prompts, context from the index, streaming

Status: done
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

## Answer

Done on 2026-12-04.

- **Runtime**: `Role::Llm` and `ModelServer::llm()` (own process, shared `idle_unload_minutes`, flags `--parallel 1 -c 10240 --reasoning off --cache-ram 0`, `-ngl` never set). `ModelServer::request_guard()` keeps the idle unload away while a stream runs and counts its end as a use.
- **Settings**: `explanations` is shown; new `custom_endpoint` and `custom_endpoint_model` (text). `CustomEndpoint::parse` accepts `localhost`, `127.0.0.1` and `::1` only (http or https), refuses `localhost@evil.com`, credentials, queries and fragments, and adds the `/v1` of a bare address. No API key setting: Ollama and LM Studio do not need one on localhost, and a key would be a secret in the settings file.
- **Install**: with explanations checked and an endpoint set, `Wanted` holds no `Feature::Explanations` (`external_explanations` instead): nothing is downloaded, the LLM files of an earlier choice are cleaned up, and the option reads as ready. Clearing the endpoint with the option checked downloads the pinned LLM; setting it frees the files.
- **Context builders** (`fennec_ai::explain::build`, over a `CodeSource` trait; `ProjectCode` is the project files plus the index): symbol (innermost definition at the line, body, then declarations of the project's types and functions it names, header first, 8 at most, 14 lines each, engine symbols left out), file (outline of at most 80 definitions, then the start), error (message, 20 lines each side of the location found as `path(12)`, `path:12` or Unreal's `[File:..] [Line: ..]`, then declarations of the symbols named, decorated linker names included). Lines are numbered so answers can cite `file:line`. Budget 8,000 tokens kept as 24,000 characters, a body taking at most 75 % of it; `truncated` says when something was cut.
- **Prompts** (fr and en, `Lang::from_tag`): the lessons of ticket 09 (stay on the code shown, say what is missing, no C++ fix for a Blueprint problem, about 200 words, `` `path/file.cpp:line` `` citations).
- **Streaming**: `stream_chat` (SSE, one thread per request) delivers tokens in order, ignores `reasoning_content`, and a cancel returns at once (the connection is dropped). `Explainer` runs it against the pinned server or the custom endpoint.
- **App**: commands `explain(id, target, lang)` and `explain_cancel`, events `ai-explain` (`started`, `token`, `done`, `cancelled`, `error` with a `code`: `explanationsOff`, `notInstalled`, `noContext`, `invalidEndpoint`, `failed`). One answer at a time: a request cancels the one before. TypeScript types and `api.ai.explain` / `explainCancel` in `ipc.ts`; the `ai-runtime` type has the `llm` role; the two new settings have labels in en and fr.
- **Tests** (all pass; clippy clean): endpoint validation, the three context builders on fixtures (budget respected, declarations found, location formats), prompts, SSE line parsing, install with an endpoint, and with the fake server: launch flags, streaming, cancel (the server sees the client leave, nothing after the cancel, idle unload waits for a stream then happens), error reply, model not downloaded, custom endpoint (model name sent, no key), unreachable endpoint.
- **Real check** (throwaway example, deleted): Qwen3-4B-Instruct-2507 launched by `ModelServer::llm` on Powerz, a symbol in French, a compiler error in English, a log error in French: first token 0.07 to 0.23 s with the model loaded (4.7 s with the load), 340 pieces in about 4.5 s, all layers on the GPU, cancel returned in microseconds. The log answer says it is not a C++ problem; the compiler answer says the definition it needs is missing.

### Left to tickets 11 to 13

- The panel (11) shows the states, the Markdown and the links; the entry points (12) send `explain` and, on `explanationsOff`, offer the download button that checks the option.
- `docs/performance.md`, GLOSSARY and architecture are ticket 13.

## Comments

2026-12-04, triage against 3a:
- Ready once 09 is resolved (it needs the model and its flags).
- Fixed a conflict with the spec: "its own idle delay" became the shared `idle_unload_minutes`.
- 3a gaps found: no streaming in the runtime, `Role` has only `Embeddings`, the installer ties `Explanations` to `llama-server` even for a custom endpoint, and the option is hidden. All folded into the acceptance above.

2026-12-04, ticket 09 resolved: the model is Qwen3-4B-Instruct-2507 (`LLM_MODEL` is already in `assets.rs`). Unblocked.
- Flags of `Role::Llm`: `--parallel 1 -c 10240 --reasoning off --cache-ram 0` (the last one halves the RAM), plus the common ones; `-ngl` never set.
- Prompts: follow the "Prompt lessons" of ticket 09 (rely only on the shown code, say what is missing, short answer, no C++ fix for Blueprint logs).
- Test context builders against the 15 tasks' shapes: a body with declarations (about 6 KB), a file (about 13 KB for a 326-line file), an error with 40 lines around it.

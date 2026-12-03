# Explanations backend: prompts, context from the index, streaming

Status: needs-triage
Type: task
Blocked by: 09

Spec: "What can be explained", "Model" (3b). Written ahead; reviewed when 3a ships.

## Acceptance

- The `explanations` option becomes visible; checking it downloads the LLM (ticket 03). The runtime of ticket 04 gets an LLM role with its own process and idle delay.
- Custom endpoint setting (OpenAI-compatible; `localhost`, `127.0.0.1` or `::1` only, anything else refused): when set, no LLM is downloaded or launched. Explanations only: semantic search always uses the pinned embedding model.
- Context builders, within an 8k token budget:
  - symbol: its body plus the declarations of the types and functions it uses, through the index;
  - file: its outline plus the start of the file;
  - error: the message, about 40 lines around its location, plus the declarations of the symbols it names.
- Prompts ask for an answer in the UI language (fr or en) and for `file:line` references in a parseable form. Thinking off.
- Tokens are streamed to the frontend (Tauri events); cancel stops generation at once.
- Tests: context builders on fixtures (budget respected, declarations found), endpoint validation, streaming and cancel with a fake server.

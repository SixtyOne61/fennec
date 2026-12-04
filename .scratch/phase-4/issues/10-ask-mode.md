# Ask mode: a question answered from semantic search by the local LLM

Status: done
Type: task
Blocked by: 07

Audit §5 "Finding features". Semantic search returns a list of chunks. For "where is X handled?", a one-shot answer citing `file:line` is more useful. One question, one answer, no history: it stays inside the "no chat" principle.

## Acceptance

- New target `Target::Question { text }`: the backend runs the semantic search (top 8 to 10 chunks, ranked as today), builds a context of those chunks (path, lines, numbered code, within the budget) and asks the LLM with a dedicated prompt (en, fr): answer the question from these excerpts only, cite `file:line`, say plainly when the excerpts do not answer it.
- Search view, Semantic mode: an "Ask" button (and `Ctrl+Enter`) next to the query, shown when both semantic search (prepared, even partially) and explanations are on; Enter keeps running the plain search. The answer goes to the AI panel (opened if closed) like an explanation, with the question as its title; the result list still shows the chunks used.
- Palette command "Ask the project...".
- Not prepared / explanations off: the button offers what is missing, as the AI panel does today.
- Tests: question context (ranking kept, budget, numbering), prompt, frontend state for the button.

## Answer

Done on 2026-12-04.

- `fennec-ai::explain`: `Target::Question { text, passages }` and `TargetKind::Question`. `Passage` (file, lines, name, kind) is built from a `SemanticHit`. The context is `Question: <text>` (at most 1,000 characters), then the first `QUESTION_PASSAGES` (10) distinct passages in the search's order, each as `// file:a-b name (kind)` and its numbered lines; each excerpt takes at most an equal share of the budget left, so a long first chunk does not crowd out the others (a short one leaves the rest to the next). Unreadable files are skipped; an empty question or no excerpt shown is `ContextError::Empty`. The title is the question's first line (100 characters).
- Prompts (en, fr): answer from these excerpts only, cite `path/file.cpp:line` for each point, say plainly when the excerpts do not answer it and what would need to be seen.
- IPC: `ExplainTarget` gets `{ kind: "question", text }`. The `explain` command runs the semantic search itself (`noContext` when semantic search is off or finds nothing, `failed` on a search error, `cancelled` if stopped meanwhile), then builds the target from the first 10 hits. No new command or event.
- Search view, Semantic mode: an Ask button next to the query, and `Ctrl+Enter`; Enter still runs the plain search. `askButton(status, explanationsOn)`: hidden while semantic search is off; `ask` once something is embedded (a partial first pass is enough); `prepare` when nothing is embedded and no pass runs (the button starts it); `preparing` (disabled) while a first pass has embedded nothing yet; `enable` while explanations are off: the question is sent to the AI panel, which offers the download / "Turn on explanations" as for other targets and sends it once the model is ready. Ask opens the AI panel (question as title, kind "Question") and runs the same semantic search for the list, the first 10 hits marked with an accent edge and the count line saying they answer the question.
- Palette: "Ask the project…" (`ask_project`, no default key, enabled while the `ai` module, the index and semantic search are on) opens the Search view in Semantic mode with the query focused.
- Tests: Rust (search order kept and numbering, ten distinct passages, budget shared so later excerpts survive a huge first one, empty question / no readable excerpt / missing file skipped, question prompts en and fr); vitest (`askButton` states, `usedForAnswer`, `targetTitle` of a question).
- Not done: no manual run in the app with real models (checks and tests only). The search runs twice for one Ask (once in the command, once for the list); the query embedding is cheap, and the order is the same.

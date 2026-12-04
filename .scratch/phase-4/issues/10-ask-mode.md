# Ask mode: a question answered from semantic search by the local LLM

Status: ready-for-agent
Type: task
Blocked by: 07

Audit §5 "Finding features". Semantic search returns a list of chunks. For "where is X handled?", a one-shot answer citing `file:line` is more useful. One question, one answer, no history: it stays inside the "no chat" principle.

## Acceptance

- New target `Target::Question { text }`: the backend runs the semantic search (top 8 to 10 chunks, ranked as today), builds a context of those chunks (path, lines, numbered code, within the budget) and asks the LLM with a dedicated prompt (en, fr): answer the question from these excerpts only, cite `file:line`, say plainly when the excerpts do not answer it.
- Search view, Semantic mode: an "Ask" button (and `Ctrl+Enter`) next to the query, shown when both semantic search (prepared, even partially) and explanations are on; Enter keeps running the plain search. The answer goes to the AI panel (opened if closed) like an explanation, with the question as its title; the result list still shows the chunks used.
- Palette command "Ask the project...".
- Not prepared / explanations off: the button offers what is missing, as the AI panel does today.
- Tests: question context (ranking kept, budget, numbering), prompt, frontend state for the button.

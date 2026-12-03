# Semantic search in the Search view

Status: ready-for-agent
Type: task
Blocked by: 06

Spec: "Interface" (3a).

## Acceptance

- A "Text | Semantic" switch in the Search view, shown only when `ai` and `semantic_search` are on. The choice is kept per project with the rest of the layout. Text search options (regex, case, globs) are hidden in Semantic mode.
- Semantic: the query is sent on Enter. Results: name, kind, `file:line`, a short excerpt, best first, 50 at most. A click opens the viewer at the line (and goes into back/forward history).
- Not prepared: the view shows "Prepare semantic search" with the expected time instead of results. During the first pass, results come from what is done, with the progress shown.
- While the model loads, the view says so; runtime errors are shown in the view.
- Texts in en and fr.
- Tests: frontend tests for the switch and the empty, not prepared, loading and result states.

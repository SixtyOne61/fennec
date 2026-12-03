# Semantic search in the Search view

Status: done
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

## Answer

Done on 2026-12-03.

- **Backend**: `EmbeddingPipeline::search(query)` embeds `task: code retrieval | query: …` (once more if the server crashed; `NotInstalled` starts the download, like a pass), then scans the store through its own read connection. What is embedded so far is searched, so results come during the first pass. Each result (`SemanticHit`) has file, first line, end line, name, kind, score and an excerpt: the first three lines of the chunk that say something (comment delimiters and `UCLASS(...)`-style macros left out), 160 characters at most. Tauri command `semantic_search`, run off the main thread.
- **Switch**: "Text | Semantic" at the top of the Search view, shown while semantic search is on (`app.semantic`, so the `ai` module, its option and the index). Kept per project in the layout (`searchMode`, Rust `Layout::search_mode`); with semantic search off the view is in Text mode whatever was saved. In Semantic mode the case, word and regex options, the globs, the engine checkbox and expand / collapse are hidden.
- **Semantic mode**:
  - The query goes on Enter only. Up to 50 results, best first: name, kind, `file:line`, excerpt. A click (or Enter on a focused result, Up / Down between them) opens the viewer at the line through `navigate`, so it goes into back / forward history.
  - Not prepared: an explanation, the "Prepare semantic search" button and the expected time, estimated from the index size (0.42 chunks per symbol and 100 chunks per second, ticket 06 on Powerz: about 10 min). After a failed pass, its error is shown under the button.
  - During the first pass: the progress (same text as the status bar) and "Results come from what is prepared so far"; queries work.
  - While a query waits on the model load: "Loading the AI model…"; runtime errors are shown in the view.
  - Texts in en and fr.
- **State logic** in `lib/semanticView.ts` (pure): `effectiveMode` (the switch), `semanticBanner` (prepare or progress), `semanticBody` (none, hint, loading, searching, error, no results, results), `prepareEstimate`. 11 tests in `semanticView.test.ts`, plus layout tests for the saved mode. The repo has no component tests, so the Svelte view itself is not tested; it was type-checked, not opened in the app.
- **Rust tests**: search returns the closest chunks with excerpts and the query prompt, empty before anything is embedded and for a blank query; a missing model is reported and asks for the download; a crash is retried; excerpts skip blank and noise lines and shorten long ones.
- **Measured on Powerz** (61,283 chunks from ticket 06, `cargo run --release -p fennec-ai --example search_bench -- <project> [ai dir] [query...]`): first query 1.5 s (model load), then 60 to 80 ms per query, query embedding and scan included (target 150 ms). Results looked right in French and English, e.g. "comment le matchmaking trouve une partie" gives `UBackendMatchmakingManager::StartMatchmaking` near the top, and "where is the damage applied to a chimera" gives `UPzMMC_BrawlzDamageCalculation` first.

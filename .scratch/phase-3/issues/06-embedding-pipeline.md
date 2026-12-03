# Embedding pipeline: first pass, incremental updates, pause during builds

Status: ready-for-agent
Type: task
Blocked by: 04, 05

Spec: "Schedule".

## Acceptance

- Command and button "Prepare semantic search" for the open project: embeds every chunk in batches through the runtime of ticket 04, with progress (done / total) and a time estimate in the status bar. Never starts by itself on project open.
- Once prepared (recorded in the vectors db), later opens and index updates (watcher) re-embed only chunks whose text hash changed and drop removed ones, in the background.
- Paused while a Build or a Play launched by Fennec is running, resumed after (same signal that pauses the index).
- Cancel stops after the current batch; what is done is kept, and "Prepare" resumes.
- Command "Rebuild semantic search" deletes the project's vectors and starts the first pass again.
- The runtime's idle delay counts from the last batch, not from the start of the pass.
- Tests: first pass and incremental update on a temp project with a fake embedder, pause and resume, cancel and resume, rebuild.
- From ticket 04: embed through `AppCore::ai_embeddings` (`ModelServer::embed`). On `RuntimeError::NotInstalled`, call `sync_ai(true)` and show the download progress instead of an error. On `Exited`, retry the batch once (the next request relaunches the server).

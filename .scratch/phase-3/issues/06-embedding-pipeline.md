# Embedding pipeline: first pass, incremental updates, pause during builds

Status: done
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

## Answer

Done on 2026-12-03.

- **Pipeline** (`fennec_ai::pipeline`): `EmbeddingPipeline`, one worker thread per project, behind two traits so tests use fakes: `Embedder` (implemented by `ModelServer`) and `ChunkSource` (`ProjectSource`: the files from `fennec-files` with its exclusions, the symbols from the index, chunks of ticket 05).
  - Files embedded: indexed code (`.h`, `.cpp`, `.cs`…) and `TEXT_EXTENSIONS`, not excluded, not cloud placeholders, text files up to 512 KB.
  - A pass first waits for the index to be up to date (`Index::is_up_to_date`, new), then compares each file with the store by text hash: new or changed chunks are embedded, chunks that only moved keep their vector and get their new lines (`VectorStore::set_lines`), the others are removed, and files gone from the project are dropped. Requests of 32 inputs; writes every 1,024 chunks, and at the end or on a stop.
  - "Prepare" runs a full pass and then marks the store prepared (`meta.prepared`). Once prepared, the pipeline checks every file when it starts (project open) and on a watcher rescan, and updates the files the watcher reports. Before that, both are ignored: nothing starts on its own.
  - Cancel stops after the current batch; what is embedded is stored, so "Prepare" only does the rest. "Rebuild" empties the store (`VectorStore::clear`, the file stays open) and runs a first pass.
  - Paused between batches while a build or a Play / Run launched by Fennec runs. The index only pauses during builds; embedding also waits during Play, which uses the GPU.
  - Errors: `Exited` retries the batch once; `NotInstalled` calls `sync_ai(true)` once (the status bar shows the download) and retries every 2 s; a request error (the server's 500 for an input over its batch) splits the batch, and a single refused chunk is embedded from the first half of its text, up to three halvings, but stored whole with its own hash so later passes leave it alone; refused at about 350 characters, the server is taken as broken and the run stops (`failed`, with the error); `Stopped` (servers stopped by Fennec) ends the run quietly.
  - The idle delay of the runtime counts from the last request, since each batch is a request.
- **Status** (`SemanticStatus`, event `semanticStatus`, command `semantic_status`): `notPrepared`, `waiting` (index), `running` (done / total, seconds left once the rate is known: measured from the end of the first batch, which includes the model load), `paused`, `needsModel`, `ready`, `failed`, plus the chunks stored.
- **App**: `Session::sync_semantic` starts the pipeline when the index is on and the `ai` module has semantic search checked, and stops it otherwise (before the clean-up, so the store can be deleted). Commands `semantic_prepare`, `semantic_rebuild`, `semantic_cancel` and palette entries "Prepare semantic search", "Rebuild semantic search", "Stop preparing semantic search". The status bar shows a "Prepare semantic search" button while not prepared (or after a failure, with the error as tooltip), then the progress with the time left and a stop button. en and fr.
- **Tests**: 16 in `pipeline_tests.rs` with a fake embedder: nothing before "Prepare", first pass, update of edited, moved, removed and new chunks, update on reopening, waiting for the index, pause between batches, pause before the pass, cancel then resume, rebuild, retry after a crash, split batches, chunks too long for the server, missing model, stopped server, pairing by hash, and a temp project followed through the real index and watcher. Frontend: `semanticLabel` and `formatEta`.
- **Measured on Powerz** (`cargo run --release -p fennec-ai --example prepare_bench -- <project> [ai dir]`, RTX 4060 Ti, GPU free, `--parallel 2`, requests of 32):
  - Index first: 9,031 files, 147,134 symbols in 39 s.
  - First pass: 61,283 chunks (every folder that is not excluded, text files included) in 611 s, 100 chunks/s, 63.7 MB of vectors. The time left shown settles after about a minute (1,707 s estimated at 50 s, about 500 s from 3 minutes on).
  - 8 chunks (2,150 to 2,508 tokens for 2,800 characters at most: 1.1 to 1.3 characters per token) are refused by the server: the first run of the bench, before the halving, skipped them and retried them at every pass. With the halving, all 61,283 are stored and a second pass sends nothing.
  - A pass with nothing to embed (project open once prepared, rescan) reads every file again: 17.5 s in the background. The bench process stayed at 74 MB.
- **For ticket 07**: `app.semantic` holds the status. The expected time before a first pass is not known by the pipeline (it counts the chunks only once the pass starts): estimate it from the index (about 0.36 chunks per symbol on Powerz) and the measured rate above. Partial results during the first pass come from the store as it fills (written every 1,024 chunks).

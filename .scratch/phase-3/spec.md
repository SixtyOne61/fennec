# Spec: Fennec Phase 3 (local AI)

Status: ready-for-agent

Phase 3 adds optional local AI to Fennec: semantic code search, then explanations of a symbol, a file or an error. Decisions were settled in a grilling session on 2026-12-03, after Phase 2 (2a, 2b, 2c) shipped as v0.4 to v0.6.

## Deliveries

- **3a (v0.7)**: semantic search (embedding model only). Tickets 01 to 08 in `.scratch/phase-3/issues/`.
- **3b (v0.8)**: explanations (a small LLM). Tickets 09 to 13, written ahead and kept `needs-triage` until 3a ships: they are reviewed then against what 3a actually built and the 3b model benchmark.

## Goals

- Useful on a large Unreal project (Powerz: 9,006 code files, 149,939 symbols and 64,022 chunks with engine headers off) while the Unreal editor is open and using the GPU.
- A single click to get started: no model to pick, no file to place, no server to install.
- Fennec itself costs nothing more when AI is not in use.

## Non-goals

- No cloud API, ever, even as an option (see [ADR-0008](../../docs/adr/0008-local-llama-server-process.md)).
- No free chat on the project, no conversation history.
- No code editing: the viewer stays read-only, AI never writes to the project.
- Engine sources are never embedded, even when the engine headers option of `index` is on.
- No ANN index (see [ADR-0009](../../docs/adr/0009-int8-vectors-in-sqlite.md)).

## Privacy

- Nothing leaves the machine. The only network access of the module is downloading the `llama-server` binary and the models, started by the user.
- Inference servers listen on `127.0.0.1` only, on a free port, with a random API key generated at each launch.
- The custom endpoint setting (3b) accepts `localhost`, `127.0.0.1` and `::1` only.

## Module `ai`

- One module `ai` (ADR-0002), **off by default**, depends on `index`. Disabled: nothing downloaded, nothing launched, nothing allocated, frontend code not loaded.
- Two options in its settings: **Semantic search** (3a) and **Explanations** (3b). Other settings: idle unload delay (minutes, default 5, 0 = never), VRAM margin (MB, default 1536).
- New crate **`fennec-ai`** (runtime, downloads, vectors, prompts), using `fennec-index` and the `fennec-files` watcher.

### Install and clean-up

- Checking an option downloads what it needs, with progress and SHA-256 check, into `%LOCALAPPDATA%\Fennec\ai\` (binary and models, shared by all projects, outside OneDrive). The checkbox is the consent: no extra dialog.
- Each option shows its disk size under the checkbox ("unchecking frees 2.5 GB").
- Unchecking **Explanations** deletes the LLM. Unchecking **Semantic search** deletes the embedding model and the vectors of every project. Disabling the module deletes everything, the `llama-server` binary included. Checking again downloads again.
- An interrupted download resumes or restarts cleanly; a file whose hash does not match is deleted.
- The `llama-server` version (llama.cpp, Vulkan build for Windows x64) and every model URL and hash are pinned in Fennec and updated with Fennec releases.

### Runtime

See [ADR-0008](../../docs/adr/0008-local-llama-server-process.md).

- One `llama-server` process per model (embeddings, LLM), started on demand, in the Fennec Job Object (killed with Fennec).
- Each process is killed after the idle unload delay without a request. Reloading shows in the status bar ("Loading AI model...").
- **GPU placement at each load**, not at install: `llama-server` fits the model in the free VRAM at launch (`--fit on --fit-target {VRAM margin}`, no `-ngl`); the rest runs on the CPU, and with too little VRAM everything does. The Unreal editor may be using most of the GPU, so the result changes from one load to the next.
- The API key is passed with `--api-key-file`, never on the command line. Few slots and a moderate batch (`--parallel 2`, batch 2048): more slots do not speed embedding up but multiply VRAM.
- A crash of `llama-server` is reported in the status bar and the next request relaunches it; it never takes Fennec down.

### Memory

- The < 250 MB target (Unreal project open and indexed, idle) covers Fennec's own processes and does not move: vectors are never loaded in Fennec's memory.
- `llama-server` is measured separately and reported in `docs/performance.md`, with no blocking target.

## 3a: Semantic search (v0.7)

### Model

- **embeddinggemma-2**, Q8 GGUF (310 MB, Apache 2.0): multilingual (French queries on English code), with a code retrieval prompt; 768-dimension vectors. Chosen by the ticket 01 benchmark over Qwen3-Embedding-0.6B (better results, half the size, faster, less VRAM).

### What is embedded

- **Chunks**: one chunk per symbol of the index that has a body or a comment (classes, functions, methods, properties, enums, macros...), text = scope + signature + leading comment + body, cut to the model's context. Non-code text files (`.ini`, `.json`, `.md`, `.txt`, `.uplugin`, `.uproject`...) are cut into windows of N lines with overlap.
- Project files only (project and its plugins), same exclusions as the index. Never the engine.

### Storage

See [ADR-0009](../../docs/adr/0009-int8-vectors-in-sqlite.md).

- 768 dimensions, int8 quantized, stored by blocks of chunks in a separate SQLite file per project: `%LOCALAPPDATA%\Fennec\ai\vectors\<hash of project path>.db`. About 50 MB for Powerz (53,712 chunks with the ticket 05 chunking). A cache: safe to delete.
- Each chunk keeps its file, line range, symbol name and kind, and a hash of its text: a chunk whose text did not change is not embedded again.
- Search: embed the query, then scan every vector from disk (no ANN index, no vectors kept in memory). Target < 150 ms on Powerz.

### Schedule

- The first pass is started by the user: command and button "Prepare semantic search" for this project, with progress and a time estimate. It never starts by itself on project open.
- After that, incremental and in the background, driven by the index updates (watcher).
- Paused while a Build or a Play launched by Fennec is running; resumes after.
- Command "Rebuild semantic search" deletes the project's vectors and starts again.

### Interface

- A "Text | Semantic" switch in the existing Search view (Ctrl+Shift+F). Semantic: a query is sent on Enter (not as you type), results are symbols or windows (name, kind, `file:line`, a short excerpt), 50 at most, best first. A click opens the viewer at the line.
- Not prepared yet: the view offers "Prepare semantic search" instead of results. Partial results are usable during the first pass, with the progress shown.

### Performance targets

Added to `scripts/measure-perf.ps1` and `docs/performance.md`:

- Search on Powerz (query embedding with the model already loaded, plus the scan) < 150 ms. Ticket 01 measured about 10 ms for the query and about 60 ms for the scan.
- First pass on Powerz: measured and reported (GPU free, and with the Unreal editor open), no threshold.
- Model load time, `llama-server` RAM and VRAM: measured and reported.
- Fennec idle RAM with AI on and the model unloaded: unchanged against v0.6 (< 250 MB).

## 3b: Explanations (v0.8)

### Model

- One LLM, chosen by the ticket 09 benchmark (2026-12-04): **Qwen3-4B-Instruct-2507** (Q4_K_M, 2.5 GB, Apache 2.0, dense, non-thinking by design), placed by `--fit` on the GPU as far as free VRAM allows. About 3.5 GB RAM and 4 GB VRAM while loaded, ~70 tokens/s with the Unreal editor open. The small MoE models (LFM2-8B-A1B, Granite-4.0-H-Tiny) were rejected on quality. Launch flags add `--cache-ram 0` (the default prompt cache would double the RAM) and `--reasoning off`.
- Users who enabled AI in v0.7 are offered the LLM download on their first "Explain": a single button "Download the explanation model (size)", which checks the Explanations option.
- Custom endpoint setting (OpenAI-compatible, `localhost` only, e.g. Ollama or LM Studio) for explanations only: when set, Fennec launches no LLM and downloads nothing for it. Semantic search always uses the pinned embedding model, since vectors depend on it.

### What can be explained

- **A symbol** (main action, from the outline or the cursor position): its body, plus the declarations of the types and functions it uses, found through the index.
- **A file**: its outline plus the start of the file, within the context budget (8k tokens).
- **An error** from Problems or the console: the message, about 40 lines around its location, plus the declarations of the symbols it names, through the index.

Answers are in the Fennec UI language (fr or en), whatever the language of the code.

### Interface

- A collapsible AI side panel on the right of the viewer. The answer streams in as markdown with clickable `file:line` links; a Stop button cancels generation. One answer at a time, no history, nothing kept when the project closes.
- Entry points: viewer context menu ("Explain this symbol", "Explain this file"), a ✨ button on each Problems row and on console error lines, palette commands. No default keybinding.

### Performance targets

- Time to first token with the model loaded, tokens per second, load time, peak RAM and VRAM, with and without the Unreal editor open: measured and reported in `docs/performance.md`.

## Test projects (author's machine)

As in Phase 2: `Bastion`, `Sandbox`, `SpaceL` (under OneDrive), and `Powerz` (`C:\Users\olivi\Desktop\Powerz\P4V\Branch\Powerz`) for the large-project measures. Author's GPU: RTX 4060 Ti, 32 GB RAM.

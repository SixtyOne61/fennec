# llama-server runtime: launch on demand, GPU placement, idle unload

Status: done
Type: task
Blocked by: 03

Spec: "Runtime", "Memory". [ADR-0008](../../../docs/adr/0008-local-llama-server-process.md).

## Acceptance

- `fennec-ai` exposes a model handle per role (embeddings now, LLM in 3b). The first request launches `llama-server` for that model and waits until it is ready; later requests reuse it.
- Launch: `127.0.0.1`, a free port, a random API key per launch passed with `--api-key-file` (a file in the `ai` folder, deleted when the process ends; never `--api-key`, which shows in the command line), in the Fennec Job Object (the `fennec-runner` one), no console window. Its output goes to the Fennec log, not to the project console.
- GPU placement at each launch is done by `llama-server` itself: `--fit on --fit-target {vram_margin_mb}`, and `-ngl` is never set (setting it disables the fit). The fit result from the server log (layers on the GPU, memory seen) is copied to the Fennec log.
- Embedding server flags (ticket 01): `--embedding --pooling mean --parallel 2 -b 2048 -ub 2048 -c 4096`.
- Idle unload: the process is killed after `idle_unload_minutes` without a request (0 = never), on project close, when the module or the option is disabled, and on Fennec exit.
- Status bar: "Loading AI model..." during load, an error with its reason if the launch or a request fails. A crashed process is relaunched by the next request; Fennec never goes down with it.
- Install (ticket 03): before a launch, if `Installer::status()` says the option is not ready, start `sync_ai(true)` and report "Downloading the AI model" instead of failing; the binary is `AiDir::server_exe(&LLAMA_SERVER)`. After a process stops, call `sync_ai(false)` so files that were in use (an unchecked option) get deleted.
- Tests: with a fake server binary (launch, ready, idle kill, crash then relaunch); the command line built from the settings (fit target, no `-ngl`, key file).

## Answer

Done on 2026-12-03.

- `fennec-ai::runtime`: `ModelServer` (one per role, `Role::Embeddings` for now), `ensure`, `post`, `embed`, `stop`, `set_options`. The first request launches the process and waits for `/health`; concurrent first requests wait for the same load. A launch gets a free port on `127.0.0.1`, a 32-byte random key in `ai\run\<role>-<n>.key` (deleted at exit, and the folder cleared at startup), and `fennec_runner::spawn` with `kill_on_exit` (Job Object) and no window.
- Flags: `--fit on --fit-target {vram_margin_mb}`, never `-ngl`, `--no-webui --offline --log-colors off -lv 4`, plus the embedding flags. The local HTTP client never uses a proxy.
- Log: `-lv 4` is needed to see the fit. At the default level the server prints neither the memory seen nor the layers placed. `is_notable` copies to the Fennec log (stderr) only the fit lines (devices and free memory, breakdown, margin kept, `offloaded N/M layers`) and errors. The last 12 lines are kept to explain a failed launch ("failed to load model ...").
- Idle unload: a watchdog per process kills it after `idle_unload_minutes` without a request, or never when set to 0. A request in flight is never cut. The process is also stopped when the option or the module is turned off, when the last project closes (`Sessions::remove`), and with Fennec (Job Object). `ServerEvent::Exited` calls `sync_ai(false)` so the files it held get deleted.
- A crash during a request returns `RuntimeError::Exited` and the status bar shows the error; the next request relaunches. A failed launch or a timeout (180 s) says why.
- Status bar: "Loading the AI model…" while loading, "AI model error" with the reason in the tooltip (`ai-runtime` event).
- Real check (throwaway example, deleted): with the pinned build and embeddinggemma-2, the first request took 2.0 to 6.0 s (load included) and the next one 6 to 166 ms, 768-dimension vectors. Fit seen: 7,178 MiB free, 484 MiB used, all 25/25 layers on the GPU. The idle kill came on time.
- Tests: a fake `llama-server` (`tests/support/fake_llama_server.rs`, a test-only bin) covers launch and reuse, the command line (fit target, no `-ngl`, key not on the command line), key file clean-up, idle kill then relaunch with a new key, crash then relaunch, failed launch, timeout, and not installed.
- **Left to ticket 06** (no caller yet): on `RuntimeError::NotInstalled`, call `sync_ai(true)` and show "Downloading the AI model" instead of an error.

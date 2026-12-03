# llama-server runtime: launch on demand, GPU placement, idle unload

Status: ready-for-agent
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

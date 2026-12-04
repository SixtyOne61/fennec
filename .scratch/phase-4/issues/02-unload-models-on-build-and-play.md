# Unload AI models on build and Play, own idle delay for the LLM

Status: done
Type: task

Audit §3.2. The explanation LLM (Qwen3-4B) holds about 4 GB of VRAM and stays loaded for `idle_unload_minutes` (5 by default) after the last answer, the same delay as the embedding model. Nothing unloads it when a build or a Play starts (`Session::set_busy` only pauses the semantic pipeline), while the Unreal editor then needs the GPU.

## Acceptance

- When a build, a Play or a Run started by Fennec begins (`set_busy` with `true`), both `llama-server` roles are stopped if they are idle (no request in flight: an explanation streaming is not cut; it stops at its end). Setting of the `ai` module `unload_on_build_and_play`, boolean, default true.
- New setting `llm_idle_unload_minutes` (default 2, 0 = never) for the LLM role; the existing `idle_unload_minutes` keeps applying to the embedding role. Both appear in the module's settings form with their help text (en, fr).
- An explanation asked during a build or a Play still works (the model loads again).
- Status bar: unchanged states; the unload is silent.
- Tests: the per-role idle delay (with the fake server of `crates/fennec-ai/tests`), stop-when-idle versus request in flight, settings parsing.
- `docs/architecture.md` (Local AI) updated.

## Answer

Done on 2026-12-04.

- Settings of the `ai` module: `unload_on_build_and_play` (bool, default true) and `llm_idle_unload_minutes` (0 to 1440, default 2, 0 = never). `idle_unload_minutes` (default 5) now applies to the embedding role only; its label says so. Both new settings are in the form, labels in en and fr (the label is the help text, like the other settings).
- `ServerOptions::for_role(role, &AiOptions)` picks the idle delay of each role; `from_settings` stays as the embedding one. `AppCore::sync_ai_runtime` applies each role's options (the delay at once, no relaunch).
- `ModelServer::stop_if_idle()` kills the process only when it is ready and nothing is in flight (`post` and `RequestGuard` count), checked under the same lock as the idle watchdog. A server still loading, or streaming an explanation, is left alone: the stream ends normally and the normal idle delay takes over.
- `AppCore::unload_ai_for_gpu()` (no-op when the setting is off) is called by `Session::set_busy` when a build or a Play/Run turns to `true`. This covers builds, Play, Run and the index pause that wraps builds (`pause_index`). Silent: only the server's own `Stopped` event, so the status bar states are unchanged. An explanation asked during a build or Play calls `ensure`, which loads the model again.
- Tests: unit (`for_role`, settings defaults, range and parsing, form order) and, with the fake server, `stop_if_idle` stops an idle server then relaunches with a new key, `stop_if_idle` refuses with a request in flight then works once it ends, and each role's delay applied live (short delay kills, "never" keeps).
- `docs/architecture.md` (Local AI) and the glossary updated.
- Left: nothing. Not measured on the author's GPU (ticket 14).

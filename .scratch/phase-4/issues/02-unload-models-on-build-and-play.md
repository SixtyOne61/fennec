# Unload AI models on build and Play, own idle delay for the LLM

Status: ready-for-agent
Type: task

Audit §3.2. The explanation LLM (Qwen3-4B) holds about 4 GB of VRAM and stays loaded for `idle_unload_minutes` (5 by default) after the last answer, the same delay as the embedding model. Nothing unloads it when a build or a Play starts (`Session::set_busy` only pauses the semantic pipeline), while the Unreal editor then needs the GPU.

## Acceptance

- When a build, a Play or a Run started by Fennec begins (`set_busy` with `true`), both `llama-server` roles are stopped if they are idle (no request in flight: an explanation streaming is not cut; it stops at its end). Setting of the `ai` module `unload_on_build_and_play`, boolean, default true.
- New setting `llm_idle_unload_minutes` (default 2, 0 = never) for the LLM role; the existing `idle_unload_minutes` keeps applying to the embedding role. Both appear in the module's settings form with their help text (en, fr).
- An explanation asked during a build or a Play still works (the model loads again).
- Status bar: unchanged states; the unload is silent.
- Tests: the per-role idle delay (with the fake server of `crates/fennec-ai/tests`), stop-when-idle versus request in flight, settings parsing.
- `docs/architecture.md` (Local AI) updated.

# ADR-0008: Local AI runs in separate llama-server processes, never in the cloud

Status: accepted (2026-12-03)

## Context

Phase 3 adds semantic search and explanations. Fennec must stay light (< 250 MB with an indexed Unreal project), its users work on proprietary studio code, and the GPU is often busy with the Unreal editor. Options were: llama.cpp linked into Fennec (`llama-cpp-2`), a `llama-server` child process, or relying on an Ollama install, plus cloud APIs.

## Decision

- Inference runs in **`llama-server` child processes** (llama.cpp, Vulkan build, CPU fallback), one per model, started on demand and killed after an idle delay. The binary and models are downloaded by Fennec on the user's click, pinned by version and SHA-256.
- **Strictly local**: no cloud provider, even as an option. Servers listen on `127.0.0.1` with a random API key. A custom OpenAI-compatible endpoint is allowed for explanations, `localhost` only.
- GPU placement is decided **at each load** from the free VRAM at that moment, keeping a configurable margin. `llama-server` does it itself (`--fit on --fit-target <MiB>`), so Fennec does not query the GPU.
- The API key is passed in a file (`--api-key-file`), not on the command line, where other processes can read it.

## Consequences

- Unloading is killing a process: RAM and VRAM are fully given back, and Fennec's own memory is unaffected. A crash in inference never takes Fennec down.
- Talking to the model goes through a local HTTP API (OpenAI-compatible), which also lets a user point explanations to Ollama or LM Studio.
- Vulkan instead of CUDA: one build for NVIDIA, AMD and Intel, no ~500 MB CUDA runtime, slightly slower on NVIDIA (not noticeable for models of 1 to 4 B parameters).
- Without a key, `llama-server` accepts requests from any web origin (it logs `CORS allows all origins`): a page open in the browser could query it. The key closes that.
- Fennec must ship and update the pinned binary and model hashes with its releases, and handle downloads, disk space and clean-up itself.
- Code never leaves the machine, so Fennec can be used on code under NDA.

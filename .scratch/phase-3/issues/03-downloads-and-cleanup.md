# Downloads, install state and clean-up

Status: ready-for-agent
Type: task
Blocked by: 02

Spec: "Install and clean-up", "Privacy". [ADR-0008](../../../docs/adr/0008-local-llama-server-process.md).

## Acceptance

- A manifest compiled into Fennec lists each asset (the `llama-server` zip, the embedding model, later the LLM): URL, SHA-256, size, and the option(s) that need it. Values from ticket 01.
- Everything goes to `%LOCALAPPDATA%\Fennec\ai\` (`bin\`, `models\`, `vectors\`). The zip is extracted to `bin\<llama.cpp version>\`.
- Checking an option downloads what it needs and is missing, with progress (status bar and settings), cancel, and resume of an interrupted download (HTTP range) or clean restart. A file whose hash does not match is deleted and reported. No extra confirmation dialog: the checkbox is the consent. The option counts as active only once its files are present and verified.
- Unchecking `semantic_search` deletes the embedding model and every project's vectors. Disabling the module deletes the whole `ai` folder. A file in use is deleted once its process has stopped.
- A pinned version change (new Fennec release) downloads the new files on next use and deletes the old ones.
- The disk size of each option is shown under its checkbox ("unchecking frees 640 MB"), in en and fr.
- No network access other than these downloads, and only after the user checked an option.
- Tests: hash mismatch, resume, interrupted extraction, clean-up per option, version change (local HTTP server in tests, no real download).

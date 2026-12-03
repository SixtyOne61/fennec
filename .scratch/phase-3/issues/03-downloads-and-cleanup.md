# Downloads, install state and clean-up

Status: done
Type: task
Blocked by: 02

Spec: "Install and clean-up", "Privacy". [ADR-0008](../../../docs/adr/0008-local-llama-server-process.md).

## Acceptance

- A manifest compiled into Fennec lists each asset (the `llama-server` zip, the embedding model, later the LLM): URL, SHA-256, size, and the option(s) that need it. Values from ticket 01.
- Everything goes to `%LOCALAPPDATA%\Fennec\ai\` (`bin\`, `models\`, `vectors\`). The zip is extracted to `bin\<llama.cpp version>\`.
- Checking an option, or enabling the module with an option already checked (`semantic_search` is on by default, ticket 02), downloads what it needs and is missing, with progress (status bar and settings), cancel, and resume of an interrupted download (HTTP range) or clean restart. A file whose hash does not match is deleted and reported. No extra confirmation dialog: the checkbox is the consent. The option counts as active only once its files are present and verified.
- Unchecking `semantic_search` deletes the embedding model and every project's vectors. Disabling the module deletes the whole `ai` folder. A file in use is deleted once its process has stopped.
- A pinned version change (new Fennec release) downloads the new files on next use and deletes the old ones.
- The disk size of each option is shown under its checkbox ("unchecking frees 420 MB": the 310 MB embedding model, the extracted server when no other option needs it, and the vectors of every project), in en and fr.
- No network access other than these downloads, and only after the user checked an option.
- Tests: hash mismatch, resume, interrupted extraction, clean-up per option, version change (local HTTP server in tests, no real download).

## Answer

Done on 2026-12-03.

- `fennec-ai`: `assets` (pinned manifest), `layout` (`AiDir`: `bin\<build>\`, `models\`, `vectors\`), `download` (resume with `Range`, SHA-256 before the final name, zip extracted through a `.extracting` folder and a `.complete` marker, unsafe zip paths refused) and `install` (`Installer`).
- `Installer::sync(wanted, download)`: one worker thread per run, gone once idle. Each run first deletes what the checked options no longer need, keyed on the pinned assets: other builds and models (older versions included), `.part` leftovers, the vectors when semantic search is off, the whole folder when the module is off. Then, when asked, it downloads what is missing. A newer request or `cancel` stops the download in progress; the `.part` file stays for a resume.
- Files in use are reported (`pendingDeletes`) and deleted at the next sync. Ticket 04 must call `AppCore::sync_ai(false)` after it stops a `llama-server`.
- Same HTTP stack as the updater (reqwest blocking, rustls with ring, system proxy, the `zip` crate): no new crate in `Cargo.lock`.
- App: the module toggle, and checking or unchecking an option, call `sync_ai`. At startup only clean-up runs, with no thread when there is no `ai` folder: a new pinned version is downloaded when the user clicks Download or on next use (ticket 04/06 call `sync_ai(true)` or check `status()` before launching). Commands `ai_install_status`, `ai_download`, `ai_cancel_download`. The `ai-install` event goes to every window.
- UI: under each option, what checking it downloads, what unchecking it frees, or "Not downloaded yet" with a Download button and the error. During a download: a progress bar and Cancel, plus "Downloading the AI model… N %" in the status bar. `lib/ai.svelte.ts` and the option component load only when the module is on.
- Verified for real once, then deleted (a throwaway example): GitHub and Hugging Face answer ranges (206) after their redirects; a full install took 4.5 s here (349 MB), and the extracted `llama-server.exe --version` prints build 12774. Semantic search frees 421 MB on disk (the extracted server is 111 MB).
- Tests: 21 new Rust tests on a local HTTP server: hash mismatch, resume, server without ranges, cancel, HTTP error, unsafe zip, interrupted extraction, clean-up per option, file in use, version change, no network without a request. There are also front tests of the texts.

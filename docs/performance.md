# Performance

Targets (spec): **idle RAM < 150 MB** for the whole process tree (WebView2 included) and **startup < 1 s**.

Measured with `scripts/measure-perf.ps1` (median of 3 runs, 10 s idle, no project open). Startup is the time until the UI page has finished loading. The release workflow measures on a GitHub Windows runner and adds the numbers to the release notes.

| Version | Date | Startup | Idle RAM | Processes | Binary | Machine |
| --- | --- | --- | --- | --- | --- | --- |
| 0.1.0 | 2026-12-01 | 226 ms | 76.5 MB | 7 | 6.2 MB | Windows 11, author's workstation |

## Console under a chatty log

JS work per 50-line batch with 50k lines in the Editor pane and the category list open (120 categories), excluding DOM updates. Measured with a throwaway vitest loop of 200 batches on the author's workstation, 2026-12-02.

| Version | Per batch | Notes |
| --- | --- | --- |
| 0.1.0 | 0.69 ms | full copy of the index array and full category rescan on every batch |
| Phase 1 bis | 0.036 ms | index array reused (revision counter), only the visible window read, categories counted incrementally |

Rows are also keyed by line object instead of absolute index, so dropping old lines (every 5k past 50k) no longer re-creates every visible row.

## Fuzzy file list (phase 2)

Target (spec phase 2, "Memory use"): on a generated 300,000-file project (250,000 `.uasset`, 30,000 code files, 20,000 files under `Intermediate/`), RAM after the first Ctrl+P is **< 20 MB above idle**.

Measured with `scripts/measure-perf.ps1 -FuzzyList`: the `fuzzy_memory` example of `fennec-files` walks the generated project (default exclusions, `*.uasset` / `*.umap` left out) with the watcher running, and reports how much its own memory grew once the walker threads are done (median of 3 runs, warm file cache). This is the backend list only; `nucleo` items (ticket 03) come on top while the picker is open. Generating the project takes about a minute the first time; it is kept in `%TEMP%\fennec-perf-300k`.

| Date | Files kept | Walk | Private bytes above idle | Working set above idle | Machine |
| --- | --- | --- | --- | --- | --- |
| 2026-12-03 | 30,002 | 158 ms | 5.8 MB | 5.4 MB | Windows 11, author's workstation |

The same run then opens the Ctrl+P picker (`FuzzyPicker`: one `nucleo` item per file, built from the list), times a few typed queries (top 50 results with match positions) and drops it, as closing the picker does.

| Date | Files | Picker build | Slowest query | Private bytes while open | After close | Machine |
| --- | --- | --- | --- | --- | --- | --- |
| 2026-12-03 | 30,002 (generated) | 1.5 ms | 2.0 ms | +3.4 MB | -0.2 MB | Windows 11, author's workstation |
| 2026-12-03 | 10,127 (Powerz) | 1.0 ms | 1.6 ms | +1.7 MB | +0.1 MB | Windows 11, author's workstation |

## Text search (phase 2)

Measured with the `text_search` example of `fennec-files` (`cargo run --release -p fennec-files --example text_search -- <root> <pattern>`) on Powerz (291,857 files, default exclusions, no user globs), warm file cache. Each search walks the disk again; files with a binary extension (`.uasset`...) are not read. "First result" is the time until the first file with matches.

| Date | Query | Files read | Matches | First result | Total | Machine |
| --- | --- | --- | --- | --- | --- | --- |
| 2026-12-03 | `UFUNCTION` | 9,869 | 7,996 | 2–10 ms | 1.6–2.7 s | Windows 11, author's workstation |
| 2026-12-03 | `GetOwner`, case, whole word | 9,869 | 1,095 | 15 ms | 2.7 s | idem |
| 2026-12-03 | `U(CLASS\|STRUCT)\(`, regex | 9,869 | 4,286 | 15 ms | 2.6 s | idem |
| 2026-12-03 | no match | 9,869 | 0 | – | 2.7 s | idem |

About 2.2 s of the total is the walk itself (290k entries, measured with an include glob matching nothing).

## Symbol index (phase 2b)

Targets (spec phase 2, "Performance targets"): full index of SpaceL < 5 s, open with an up-to-date index (navigation ready) < 300 ms, go to definition < 50 ms, idle RAM of an Unreal project open and indexed < 250 MB (whole process tree). The engine headers index has no threshold: it is measured and reported.

Measured with `scripts/measure-perf.ps1 -Index` (the `index_project` and `index_engine` examples of `fennec-index`, release build, 2 parsing threads, a temporary database, one run each, warm file cache, on the author's workstation, 2026-12-03). "Slowest definition" is the worst of three lookups of go to definition, including the include graph walk. The peak is the working set of the measuring process.

| Date | C++ files | Full index | Reopen (up to date) | Slowest definition | Database | Peak RAM |
| --- | --- | --- | --- | --- | --- | --- |
| 2026-12-03 | 277 (SpaceL) | 0.8 s | 35 ms | 3.5 ms | 3.1 MB | 42 MB |
| 2026-12-03 | 1,082 (SpaceL with its `.claude/worktrees/` copies) | 6.7 s | 85 ms | 4.3 ms | 8.6 MB | 49 MB |

SpaceL now holds 277 C++ files, not the ~555 the spec counted; the folder also contains full copies of the project under `.claude/worktrees/` (805 more files), which Fennec indexes like any other folder: leave them out with `.claude/worktrees/` in the `files.exclude` setting. With the copies the index takes 6.7 s, a little over the target, which was set for the project alone (about 6 ms per file here, so ~3.3 s for 555 files). Reopening with an up-to-date index compares file sizes and dates and parses nothing (`0 files parsed`).

Engine headers (`Powerz_UE5.7`, `Public/` and `Classes/` of `Engine/Source` and `Engine/Plugins`, 24,748 of its 80,435 headers):

| Date | Headers | Symbols | First build | Database | Reopen (frozen) | Ctrl+T snapshot | Peak RAM |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-12-03 | 24,748 | 789,658 | 125 s cold disk cache, 32 s warm | 140 MB | 9 ms | 1.4 s | 293 MB |

The engine is indexed once per engine build and then not looked at again, so the cost is paid once; progress shows in the status bar and turning the option off stops it. Two things to know: the peak RAM is the whole process while it builds and then builds the Ctrl+T list, and the first Ctrl+T with the engine attached takes about 1.4 s to build its list of 694,082 distinct names (without the engine it is a few milliseconds).

Whole app (WebView2 included), Unreal project open and indexed, after a long working session with the console receiving logs (v0.5.1, caps on console memory in place):

| Date | Version | RAM (whole process tree) | Target | How |
| --- | --- | --- | --- | --- |
| 2026-12-03 | 0.5.1 | 172 MB | < 250 MB | Read by the author on the running app after a long session; not produced by `measure-perf.ps1` |

This is the reference figure for phase 2 (before 2c). It is a single reading of a busy session, not a controlled idle measurement; `./scripts/measure-perf.ps1 -Exe target/release/fennec.exe -Open <project> -IdleSeconds 15` (no other Fennec running) remains available for a repeatable number.

## C# symbols (phase 2c)

Same method as the symbol index above (`index_project` example, release build, 2 threads, temporary database, warm file cache, author's workstation, 2026-12-03, `.claude/worktrees/` excluded for SpaceL). `*.cs` files are indexed with the C++ ones, so the "files" column now counts both.

| Project | Files | Full index | Reopen (up to date) | Slowest definition | Database |
| --- | --- | --- | --- | --- | --- |
| SpaceL (277 C++, 9 C#) | 286 | 0.83 s (v0.5.1, C++ only: 0.83 s) | 30 ms | under 1 ms | 3.1 MB |
| Bastion (308 C++, 9 C#) | 317 | 0.93 s | 57 ms | 4 ms | 3.3 MB |
| Powerz (8,859 C++, 172 C#) | 9,031 | 47 s | 38 s | not measured | 34 MB |

Adding C# changes nothing measurable: SpaceL takes the same time as on v0.5.1 and Powerz gains 172 files and 833 symbols for the same time. The first run after a cold disk cache is slower (SpaceL 2.4 s, Bastion 1.8 s).

**Powerz reopens slowly, and did before 2c.** With nothing to parse (`0 files parsed`) v0.5.1 takes 38.6 s to be ready on Powerz and this version 37.9 s: the time is the walk of its 291,857 files (with `.p4ignore` and the exclusions) that compares dates and sizes, not parsing. The spec's "open with an up-to-date index < 300 ms" target was set for SpaceL; on a Perforce workspace of this size it is not met. Since then the index walks only the code folders of Unreal projects (phase 4, ticket 04): on 2026-12-26 Powerz (9,176 files) takes 6.3 s for a full index and 206 ms to reopen (one run of the `index_project` example, no LTO, disk cache not controlled).

Idle RAM of the whole app is not remeasured for 2c: the reference reading (172 MB, v0.5.1) is above.

## Semantic search (phase 3a, ticket 01 benchmark)

Throwaway benchmark on Powerz (64,022 chunks), 2026-12-03, author's workstation (RTX 4060 Ti 8 GB, i7-12700KF, 32 GB), llama.cpp `b12774` Vulkan, `--parallel 2`, batch 2048. Details and quality numbers in `.scratch/phase-3/issues/01-embedding-benchmark.md`.

| Model | Where | Chunks/s | Query | Load | Server RAM | VRAM |
| --- | --- | --- | --- | --- | --- | --- |
| embeddinggemma-2 Q8 (chosen) | GPU, Unreal editor open | 88-104 | ~10 ms | 1.6-2.4 s | 441-547 MB | 0.6-1.0 GB |
| embeddinggemma-2 Q8 (chosen) | CPU only | 17 | 46 ms | 1.4 s | 454 MB | - |
| Qwen3-Embedding-0.6B Q8 | GPU, editor closed | 72 | 9 ms | 2.0 s | 791 MB | 1.4 GB |
| Qwen3-Embedding-0.6B Q8 | GPU, editor open | 51 | 12 ms | 1.6 s | 813 MB | 1.2 GB |

Scan of 300,000 int8 vectors of 256 bytes from SQLite in Rust: 155 ms with one row per vector, 92 ms with blocks of 1,024 vectors per row. Fennec's own measures are in the next section.

Vector store of Fennec (ticket 05, `cargo run --release -p fennec-ai --example scan_bench [chunks]`): 100,000 chunks of 768 int8 values in blocks of 1,024, search with top 50 in 59 ms median (57-88 ms), 91 MB on disk; 64,022 chunks in 59-75 ms, 58 MB. Chunking Powerz (`Source`, `Plugins`, `Config`): 53,712 chunks, 2,595 of them text windows, 551 characters median, 8 % capped at the limit.

## Semantic search (phase 3a)

Targets (spec phase 3, "Performance targets"): a search on Powerz (query embedding with the model loaded, plus the scan) **< 150 ms**; Fennec's idle RAM with AI on and the model unloaded **unchanged against v0.6 (< 250 MB)**. The first pass, the model load and `llama-server`'s RAM and VRAM have no threshold: they are measured and reported.

Measured with `scripts/measure-perf.ps1 -Semantic -SemanticProject <project>` (examples `prepare_bench` and `search_bench` of `fennec-ai`, release build): the project is indexed into a temporary database, the first pass embeds every chunk, a second pass finds nothing to embed, the model is stopped; then the first query (which loads the model) and 12 more (4 queries, 3 times each) are timed. The script follows `llama-server` meanwhile: peak working set, and peak dedicated GPU memory (Windows GPU counters, read every 5 s). "Kept by Fennec" is the growth of the measuring process's private bytes from before the pipeline starts to after the pass, with the model unloaded: what the pipeline holds while idle (its thread, its SQLite connections).

Powerz (9,031 code files, 147,134 symbols; 61,283 chunks: symbols and text windows of every folder that is not excluded), author's workstation (RTX 4060 Ti 8 GB, i7-12700KF, 32 GB), llama.cpp `b12774` Vulkan, embeddinggemma-2 Q8, `--parallel 2`, requests of 32 chunks, GPU free:

| Date | Chunks | First pass | Chunks/s | First query (model load) | Query (median, max) | llama-server RAM | llama-server VRAM | Kept by Fennec | Vectors |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-12-04 | 61,283 | 11.6 min | 88 | 2.0 s | 68 ms (71 ms) | 692 MB | 546 MB | 20 MB | 64 MB |

- **Search**: 68 ms, within the 150 ms target. The first query also loads the model (2.0 s); after the idle delay (5 min by default) the model is unloaded and the next query loads it again.
- **First pass**: 11.6 minutes here; an earlier run of the same pass (ticket 06, without the measuring script) took 10.2 minutes (100 chunks/s). It runs in the background, pauses during builds and Play, and resumes where it stopped. 8 of the 61,283 chunks are refused by the server at full length (more than 2,048 tokens for 2,800 characters) and embedded from the first half of their text.
- **A pass with nothing to embed** (project opened once prepared, watcher rescan) reads every file again and compares hashes: 22 s in the background (17.5 s in the ticket 06 run).
- **`llama-server`**: 692 MB of RAM at its peak and 546 MB of video memory (the fit projected 484 MiB), all given back when it stops.
- **Fennec's own memory** with the model unloaded grows by about 20 MB with semantic search on. The whole-app reading with AI on and no model loaded is in the explanations section below: 105 MB on Powerz with semantic search prepared.
- **With the Unreal editor open**: not measured here. The ticket 01 benchmark found 88 to 104 chunks/s on the GPU with the editor open (VRAM margin respected); the measure is to be repeated with the editor open during the daily validation of v0.7.

## Explanations (phase 3b)

Targets (spec phase 3, "Performance targets"): time to first token with the model loaded, tokens per second, load time, peak RAM and VRAM of the LLM, with and without the Unreal editor open, are measured and reported, no threshold; Fennec's idle RAM with AI on and the model unloaded stays **< 250 MB**.

Measured with `scripts/measure-perf.ps1 -Explain -ExplainProject <project>` (example `explain_bench` of `fennec-ai`, release build): the project is indexed into a temporary database, the LLM is loaded (`ModelServer::llm`, the app's flags, default VRAM margin), then 8 answers are asked in French, one after the other, through `Explainer` as the app does: 4 symbols (the first project definition, by path, of common Unreal overrides such as `BeginPlay` or `Tick`, 10 to 200 lines), the files of the first two, a compiler error at a line of the first and a linker error naming the second. "First token" runs from the request to the first piece of text, the model being loaded; tokens per second are counted from the first token to the end (`llama-server` sends one event per token). The script follows the `llama-server` started by the example (not one of a Fennec running meanwhile): peak working set, and peak dedicated GPU memory (Windows GPU counters, read every 5 s). "Kept by Fennec" is the growth of the measuring process's private bytes from before the model is launched to after it is stopped.

Powerz (9,031 code files, 147,134 symbols), author's workstation (RTX 4060 Ti 8 GB, i7-12700KF, 32 GB), llama.cpp `b12774` Vulkan, Qwen3-4B-Instruct-2507 Q4_K_M:

| Date | GPU | Answers | Model load | First token (median, max) | Tokens/s (median, min) | llama-server RAM | llama-server VRAM | Kept by Fennec |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-12-04 | Unreal editor open on Powerz, idle (3.3 GB of VRAM in use before) | 8 | 4.2 s | 284 ms (2.1 s) | 65 (50) | 3,519 MB | 3,951 MB | 1.2 MB |
| 2026-12-04 | GPU free (editor closed, 1.3 GB of VRAM in use before) | 8 | 2.4 s | 185 ms (1.6 s) | 86 (67) | 3,519 MB | 3,951 MB | 1.0 MB |

- **First token**: 0.1 to 0.4 s for a symbol or an error (contexts of 1,200 to 3,500 characters), editor open or not. The slowest, 1.6 s with the GPU free and 2.1 s with the editor open, is a large file cut at the 24,000-character budget: the whole prompt is read before the first token (about 4,900 tokens/s in ticket 09). With the editor open, one answer at 0.9 s was the second request after the load (Vulkan pipelines, ticket 09).
- **Generation**: 84 to 89 tokens/s with the GPU free, 62 to 66 with the editor open (a quarter slower), and 67 and 50 for the long file prompt; answers of 290 to 410 tokens, so 4 to 6 s each. Ticket 09 found 86 (editor closed) and 72 (editor open) with its own harness.
- **Load**: 2.4 s with the GPU free, 4.2 s with the editor open (ticket 09: 3.4 s and 4.3 s). After the idle delay (5 min by default) the model is unloaded, and the next explanation pays the load again.
- **`llama-server`**: 3.5 GB of RAM at its peak and 3.9 GB of video memory in both runs, all layers on the GPU (the fit projected 3,902 MiB; with the editor idle there was room); everything is given back when it stops. With the embedding model loaded too, add the figures of the semantic search section.
- **Fennec's own memory**: about 1 MB more once the model is unloaded (the HTTP client and the explainer).

Whole app (WebView2 included) with the `ai` module on, both options checked, no model loaded, measured with `./scripts/measure-perf.ps1 -Exe target/release/fennec.exe -Open <Powerz.uproject> -IdleSeconds 90` (median of 3 runs; 90 s because reopening the Powerz index takes about 40 s; no `llama-server` started during the runs):

| Date | Build | Project | RAM (whole process tree) | Processes | Target |
| --- | --- | --- | --- | --- | --- |
| 2026-12-04 | `main` after ticket 13 (0.7.0 + 3b) | Powerz, indexed, semantic search prepared (the pipeline checked the files on open, nothing to embed) | 105.2 MB | 7 | < 250 MB |
| 2026-12-04 | idem | Powerz (another workspace), indexed, semantic search not prepared | 88.8 MB | 7 | < 250 MB |

Well within the target, and lower than the 172 MB read on v0.5.1 after a long session with a busy console: these are controlled readings 90 s after opening, the console nearly empty. Startup was 258 to 276 ms (UI loaded).
- **Under VRAM pressure** (editor in Play): not measured, as in ticket 09; the fit would then leave layers on the CPU, with fewer tokens per second.

## Debugger (module `debug`)

Targets (spec of the debugger, "Product principles"): Fennec's idle RAM with the module on and no session does not move (< 250 MB with an indexed Unreal project); the debug host exists only during a session and gives everything back when it ends. Measured on 2026-12-11 on **a laptop (Ryzen 7 6800U, 16 GB)**, not the workstation of the sections above: the full Powerz editor does not fit beside a debugger there (it reaches 6+ GB while loading and died twice), so the measures that need the editor up are to be repeated on the workstation (ticket 10 of the debugger).

Whole app, `./scripts/measure-perf.ps1 -Exe target/release/fennec.exe -Open <Powerz.uproject> -IdleSeconds 90` (median of 3 runs, after a warm-up run that indexed Powerz; `ai` module off in both, to keep a semantic first pass out of the reading):

| Date | Build | `debug` module | RAM (whole process tree) | Processes | Startup |
| --- | --- | --- | --- | --- | --- |
| 2026-12-11 | `main` + debugger tickets 01-09 and 11 | off | 103.6 MB | 7 | 446 ms |
| 2026-12-11 | idem | on, no session | 103.9 MB | 7 | 426 ms |

Debug host (`fennec.exe debug-host`, release), private memory, Powerz DebugGame Editor (engine with its PDBs), a breakpoint in a project `Tick`, driven over DAP by a script:

| Scenario | Host private memory | Times |
| --- | --- | --- |
| Launch, no breakpoint, editor loading | 25–41 MB | — |
| Launch, breakpoint set before | 203 MB peak, 43 MB after the bind | bound 40 s after launch, when the project module loads |
| Attach to a running editor, then a breakpoint | 202 MB | `setBreakpoints` 1.5 s; hit 8.5 s after attaching |
| Paused, after a 13-frame stack (project, Core, Launch) | 374 MB | `stackTrace` about 1 s |
| Expanding `this` (a `UWorldSubsystem`) 3 levels | 816 MB, still growing (stopped: the laptop's free memory fell under 1.5 GB) | — |
| After Stop / Detach | the host process has exited (0) | exits at once |

Before ticket 11 a single breakpoint made the host read every module's PDB: over 5 GB in under a minute on attach, `setBreakpoints` unanswered after 2 minutes. Locals are the next cost: the data model loads the PDBs of the types it walks (CoreUObject, Engine...), hundreds of MB.

Measured again on 2026-12-29 on **the workstation (i7-12700KF, 32 GB)**, with the editor fully up: Powerz DebugGame Editor, the host of the installed v0.12.1 driven over DAP, warm disk cache, one run each unless said otherwise.

| Scenario | Time | Host private memory |
| --- | --- | --- |
| Editor's main window, without a debugger | 10.5, 11.5 and 12.0 s (3 runs) | — |
| Editor's main window, under Debug, no breakpoint | 12.9 s | 42 MB |
| Launch with a breakpoint in a project `Tick`, first hit | 18.6 s | 217 MB |
| Attach to a running editor | 1.3 s | 44 MB |
| Paused, 12-frame stack / the locals | 0.3 s / 0.5 s | 396 MB / 567 MB |
| Expanding `this` (15 members) | 0.11 s | 606 MB |
| Expanding `this` 3 levels | 13 s with the reads | 1,166 MB |
| Stop | editor gone in 0.5–0.7 s | the host process has exited |

From the UI (debug build of Fennec), the build check before Debug takes 2 to 5 s; the first launch, cold, took 43 s to reach the breakpoint after an early stop, the next one 17 s.

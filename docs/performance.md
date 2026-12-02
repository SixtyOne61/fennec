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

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

# Performance

Targets (spec): **idle RAM < 150 MB** for the whole process tree (WebView2 included) and **startup < 1 s**.

Measured with `scripts/measure-perf.ps1` (median of 3 runs, 10 s idle, no project open). Startup is the time until the UI page has finished loading. The release workflow measures on a GitHub Windows runner and adds the numbers to the release notes.

| Version | Date | Startup | Idle RAM | Processes | Binary | Machine |
| --- | --- | --- | --- | --- | --- | --- |
| 0.1.0 | 2026-12-01 | 226 ms | 76.5 MB | 7 | 6.2 MB | Windows 11, author's workstation |

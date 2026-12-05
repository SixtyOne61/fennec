# Index performance targets and docs

Status: done
Type: task
Blocked by: 13

Spec: "Performance targets".

## Acceptance

- `scripts/measure-perf.ps1` measures: full index of SpaceL < 5 s, open with an up-to-date index (navigation ready) < 300 ms, go to definition < 50 ms, idle RAM of an Unreal project open and indexed < 250 MB, engine headers index reported.
- `docs/performance.md`, `docs/architecture.md`, `GLOSSARY.md`, `README.md` and `CHANGELOG.md` describe 2b.
- The phase 2 spec marks 2b delivered. v0.5.0 is released with the `release` skill once the author has validated the tickets in daily use.

## Done / left

- Done: `scripts/measure-perf.ps1 -Index` (project index, reopen, definitions, engine headers), numbers and notes in `docs/performance.md`, `docs/architecture.md`, `GLOSSARY.md`, `README.md`, the phase 2 spec. `CHANGELOG.md` points to `docs/releases`, where the release skill writes the 0.5.0 notes.
- Left for the author: the idle RAM of the whole app with an Unreal project open and indexed (< 250 MB). Fennec refuses a second instance, so close it and run `./scripts/measure-perf.ps1 -Exe target/release/fennec.exe -Open <project> -IdleSeconds 15`. Then v0.5.0 with the `release` skill, once the tickets are validated in daily use.

## Closed

2026-12-05: the whole-app idle RAM was measured in phase 3 ticket 13 (105.2 MB on Powerz indexed, target < 250 MB met); the 0.5.0 release is long past (current 0.8.x).

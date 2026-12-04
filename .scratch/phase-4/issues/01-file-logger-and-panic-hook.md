# File logger and panic hook

Status: done
Type: task

Audit §4. Today no logger is installed: the `log::` calls of the crates go nowhere, and `eprintln!` output is lost in release builds (`windows_subsystem = "windows"`). With `panic = "abort"`, a panic in any background thread closes Fennec without a trace.

## Acceptance

- A small file logger, installed first thing in `fennec_app_lib::run()`: `%LOCALAPPDATA%\Fennec\logs\fennec.log`, rotated by size (e.g. 512 KB, keep 2 old files), one line per record with time, level, target, message. Info and above by default; `FENNEC_LOG=debug` raises it. Prefer a tiny hand-written `log::Log` implementation or a very small crate; no `tracing` stack. Debug builds also print to stderr.
- Every `eprintln!` outside tests, examples and benches is replaced by `log::warn!`/`log::error!`/`log::info!` as fits.
- A panic hook writes the panic message, the thread name and a backtrace (`std::backtrace::Backtrace::force_capture`) to the log, and to `%LOCALAPPDATA%\Fennec\logs\crash-<timestamp>.txt`, before the process aborts.
- Settings > General (or the palette) gets "Open logs folder".
- The logger costs nothing measurable at idle (no thread, buffered writes flushed per record or per line).
- Tests: rotation, level filter, record format.
- `docs/architecture.md` "Data on disk" lists the logs folder.

## Answer

Done on 2026-12-04.

- `app/src-tauri/src/logging.rs` (tests in `logging_tests.rs`): a hand-written `log::Log` (`FileLogger`), no new logging crate and no thread. Installed first in `run()`. File `%LOCALAPPDATA%\Fennec\logs\fennec.log`, one line per record (`2026-12-04T12:34:56.789Z WARN  target message`, UTC, newlines of a message escaped), one unbuffered `write_all` per record so nothing is lost to a crash. Rotation at 512 KB, 2 old files (`fennec.1.log`, `fennec.2.log`). Info by default, `FENNEC_LOG=error|warn|info|debug|trace|off` changes it. Debug builds also print to stderr. Without a local data folder nothing is written to disk.
- Every non-test `eprintln!` (core.rs, session.rs) became `log::error!`/`warn!`/`info!`. The llama-server lines already filtered by `fennec-ai` as notable (fit, errors) go to `info` with target `llama-server`.
- Panic hook: logs thread name, location, message and `Backtrace::force_capture` to the log, and writes `crash-<UTC timestamp>.txt` in the logs folder, then calls the previous hook. It runs before the abort of `panic = "abort"`.
- "Open logs folder": palette action (`open_logs_folder` command opening Explorer on the folder, created if missing), strings in `en.ts` and `fr.ts`. Not added to Settings > General (the ticket allowed either).
- `docs/architecture.md` "Data on disk" lists the logs folder.
- Tests: record format, date conversion, `FENNEC_LOG` parsing, level filter, rotation (size, number of files, oldest dropped), appending to an existing file, crash file name and content.
- Left: the panic hook itself is not exercised by a test (process-global); the report content is.

# File logger and panic hook

Status: ready-for-agent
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

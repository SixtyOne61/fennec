//! `fennec.exe debug-host` (ADR-0012): the process that runs DbgEng during a
//! debug session and speaks DAP on stdin/stdout. Branched in `main` before
//! anything of the app (Tauri, single instance, settings) is touched, like
//! `fennec mcp`; it logs to `fennec.log`, never to stdout.

/// Runs the host and gives its exit code for `fennec debug-host`; `None` for
/// any other command line.
pub fn run_from_args() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next()?;
    if first != "debug-host" || args.next().is_some() {
        return None;
    }
    crate::logging::init();
    #[cfg(windows)]
    {
        Some(fennec_debug::host::run())
    }
    #[cfg(not(windows))]
    {
        log::error!("debug-host: Windows only");
        Some(2)
    }
}

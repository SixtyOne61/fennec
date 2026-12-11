//! The debug host as Fennec runs it: `fennec.exe debug-host` started by
//! `fennec-runner` in its own job (killed with Fennec), a [`Client`] on its
//! stdin and stdout.

use crate::client::{Client, Incoming};
use fennec_core::CommandSpec;
use fennec_runner::ProcessHandle;
use std::path::Path;

/// A running debug host.
pub struct Adapter {
    pub client: Client,
    pub process: ProcessHandle,
}

/// The command that starts the host: `<exe> debug-host`, no window, killed
/// with Fennec (a process it launched is in the same job).
pub fn host_command(exe: &Path) -> CommandSpec {
    let cwd = exe.parent().unwrap_or(Path::new("."));
    let mut spec = CommandSpec::new(exe, cwd).arg("debug-host");
    spec.kill_on_exit = true;
    spec.hide_window = true;
    spec
}

impl Adapter {
    /// Starts the host of `spec`. `on_message` gets its events then one
    /// [`Incoming::Closed`]; `on_exit` its exit code once it has ended
    /// (`killed`: by [`ProcessHandle::kill`]).
    pub fn start(
        spec: &CommandSpec,
        on_message: impl FnMut(Incoming) + Send + 'static,
        on_exit: impl FnOnce(Option<i32>, bool) + Send + 'static,
    ) -> std::io::Result<Adapter> {
        let p = fennec_runner::spawn_piped(spec, on_exit)?;
        log::info!(
            "debug: host started (pid {}): {}",
            p.handle.pid(),
            spec.display()
        );
        let client = Client::start(p.stdout, p.stdin, on_message);
        Ok(Adapter {
            client,
            process: p.handle,
        })
    }
}

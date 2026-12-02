//! Memory taken by the fuzzy file list of a project, for
//! `scripts/measure-perf.ps1 -FuzzyList`.
//!
//! ```text
//! cargo run --release -p fennec-files --example fuzzy_memory -- <project>
//! ```
//!
//! Prints one JSON line: files kept, walk time, and the process's private
//! bytes and working set before and after (watcher running, walker threads
//! finished).

use fennec_files::{DEFAULT_FUZZY_EXCLUDES, ProjectFiles};
use std::time::{Duration, Instant};

fn main() {
    let root = std::env::args()
        .nth(1)
        .expect("usage: fuzzy_memory <project folder>");
    let fuzzy: Vec<String> = DEFAULT_FUZZY_EXCLUDES
        .iter()
        .map(|s| s.to_string())
        .collect();
    let files = ProjectFiles::new(&root, &[], &fuzzy);
    std::thread::sleep(Duration::from_millis(200));
    let (private0, ws0) = memory();

    let start = Instant::now();
    let count = files.with_fuzzy_list(|l| l.len());
    let walk_ms = start.elapsed().as_millis();
    // Let the walker threads exit before measuring what stays.
    std::thread::sleep(Duration::from_secs(1));
    let (private1, ws1) = memory();

    println!(
        "{{\"files\":{count},\"walk_ms\":{walk_ms},\"private_before\":{private0},\"private_after\":{private1},\"ws_before\":{ws0},\"ws_after\":{ws1}}}"
    );
    drop(files);
}

/// (private bytes, working set) of this process.
#[cfg(windows)]
fn memory() -> (usize, usize) {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut c: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    c.cb = size;
    // SAFETY: `c` is a valid, writable PROCESS_MEMORY_COUNTERS_EX of `size` bytes.
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut c).cast::<PROCESS_MEMORY_COUNTERS>(),
            size,
        )
    };
    assert!(ok != 0, "GetProcessMemoryInfo failed");
    (c.PrivateUsage, c.WorkingSetSize)
}

#[cfg(not(windows))]
fn memory() -> (usize, usize) {
    (0, 0)
}

//! Memory taken by the fuzzy file list of a project, for
//! `scripts/measure-perf.ps1 -FuzzyList`.
//!
//! ```text
//! cargo run --release -p fennec-files --example fuzzy_memory -- <project>
//! ```
//!
//! Prints one JSON line: files kept (fuzzy, and searchable by text search:
//! one list serves both), walk time, and the process's private
//! bytes and working set before and after (watcher running, walker threads
//! finished); then the Ctrl+P picker: build time, slowest of a few typed
//! queries, private bytes while open and after it is dropped.

use fennec_files::{DEFAULT_FUZZY_EXCLUDES, FuzzyPicker, MAX_RESULTS, ProjectFiles};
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
    let (count, searchable) = files.with_fuzzy_list(|l| (l.len(), l.searchable_len()));
    let walk_ms = start.elapsed().as_millis();
    // Let the walker threads exit before measuring what stays.
    std::thread::sleep(Duration::from_secs(1));
    let (private1, ws1) = memory();

    // Ctrl+P picker open: nucleo items on top of the list, then freed.
    let start = Instant::now();
    let mut picker = files.with_fuzzy_list(|l| FuzzyPicker::new(l, &[]));
    let open_ms = start.elapsed().as_secs_f64() * 1000.0;
    let mut query_ms: f64 = 0.0;
    for q in [
        "f",
        "fi",
        "fil",
        "file",
        "file1",
        "file12",
        "mod4 file12",
        "sub3/file",
    ] {
        let t = Instant::now();
        std::hint::black_box(picker.search(q, MAX_RESULTS));
        query_ms = query_ms.max(t.elapsed().as_secs_f64() * 1000.0);
    }
    let (private2, _) = memory();
    drop(picker);
    let (private3, _) = memory();

    println!(
        "{{\"files\":{count},\"searchable\":{searchable},\"walk_ms\":{walk_ms},\"private_before\":{private0},\"private_after\":{private1},\"ws_before\":{ws0},\"ws_after\":{ws1},\"picker_open_ms\":{open_ms:.1},\"picker_query_ms\":{query_ms:.1},\"private_picker\":{private2},\"private_closed\":{private3}}}"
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

//! First pass of semantic search on a real project with the real model
//! (tickets 06 and 08): index, then embed every chunk, printing the
//! progress, then a pass with nothing to embed. Ends with one `JSON {...}`
//! line for `scripts/measure-perf.ps1 -Semantic`.
//! `cargo run --release -p fennec-ai --example prepare_bench -- <project> [ai dir]`
//! The ai dir defaults to `%LOCALAPPDATA%\Fennec\ai` (the model must be
//! installed there); the index and the vectors go to a temporary folder
//! (`FENNEC_KEEP_VECTORS=1` keeps the vectors of the last run).

use fennec_ai::{AiDir, EmbeddingPipeline, ModelServer, SemanticState, ServerEvent, ServerOptions};
use fennec_files::ProjectFiles;
use fennec_index::{Index, IndexOptions};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args
        .next()
        .expect("usage: prepare_bench <project> [ai dir]");
    let dir = args
        .next()
        .map(AiDir::new)
        .or_else(AiDir::system)
        .expect("no ai dir");
    let tmp = std::env::temp_dir().join("fennec-prepare-bench");
    if std::env::var_os("FENNEC_KEEP_VECTORS").is_none() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    let _ = std::fs::remove_file(tmp.join("index.db"));
    std::fs::create_dir_all(&tmp).expect("temp dir");

    let t = Instant::now();
    let files = Arc::new(ProjectFiles::new(&root, &[], &[]));
    let index = Arc::new(
        Index::open(
            files.clone(),
            &tmp.join("index.db"),
            IndexOptions::default(),
            |_| {},
        )
        .expect("index"),
    );
    assert!(index.wait_until_ready(Duration::from_secs(1800)), "index");
    let index_s = t.elapsed().as_secs_f64();
    let status = index.status();
    println!(
        "index: {} files, {} symbols in {index_s:.1} s",
        status.files, status.symbols
    );
    let private_before = memory();

    // `llama-server` logs the device memory it plans to use when it fits
    // the model: "projected to use 484 MiB of device memory".
    let vram = Arc::new(AtomicU64::new(0));
    let server = {
        let vram = vram.clone();
        ModelServer::embeddings(dir, ServerOptions::default(), move |e| {
            if let ServerEvent::Log(_, line) = e {
                if let Some(mib) = line
                    .split("projected to use ")
                    .nth(1)
                    .and_then(|r| r.split(' ').next())
                    .and_then(|n| n.parse().ok())
                {
                    vram.store(mib, Ordering::SeqCst);
                }
                if !line.contains("too large") {
                    println!("[llama-server] {line}");
                }
            }
        })
    };
    let t = Instant::now();
    let pipeline = EmbeddingPipeline::for_project(
        files,
        index,
        Arc::new(server.clone()),
        &tmp.join("vectors.db"),
        |_| {},
        || println!("the model is not installed"),
    )
    .expect("pipeline");
    pipeline.prepare();
    let mut last = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(200));
        let s = pipeline.status();
        match s.state {
            SemanticState::Ready if s.prepared => break,
            SemanticState::Failed => panic!("failed: {:?}", s.error),
            _ => {}
        }
        if last.elapsed() > Duration::from_secs(10) {
            last = Instant::now();
            println!(
                "{:?} {} / {}, eta {:?} s, {:.0} s elapsed",
                s.state,
                s.done,
                s.total,
                s.eta_seconds,
                t.elapsed().as_secs_f64()
            );
        }
    }
    let s = pipeline.status();
    let pass_s = t.elapsed().as_secs_f64();
    let db_mb = std::fs::metadata(tmp.join("vectors.db")).map_or(0, |m| m.len()) as f64 / 1e6;
    println!(
        "first pass: {} chunks in {pass_s:.0} s ({:.0} chunks/s), {db_mb:.1} MB",
        s.chunks,
        s.chunks as f64 / pass_s
    );
    // A second pass finds nothing to embed.
    let t = Instant::now();
    pipeline.prepare();
    std::thread::sleep(Duration::from_millis(300));
    loop {
        let s = pipeline.status();
        match s.state {
            SemanticState::Ready => break,
            SemanticState::Failed => panic!("failed: {:?}", s.error),
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let check_s = t.elapsed().as_secs_f64();
    println!("check with nothing to embed: {check_s:.1} s");

    // What Fennec keeps once the model is unloaded: the pipeline idle.
    server.stop();
    std::thread::sleep(Duration::from_secs(2));
    let private_idle = memory();
    let mb = |b: usize| b as f64 / (1024.0 * 1024.0);
    println!(
        "JSON {{\"files\":{},\"symbols\":{},\"index_s\":{index_s:.1},\"chunks\":{},\"pass_s\":{pass_s:.0},\"chunks_per_s\":{:.0},\"db_mb\":{db_mb:.1},\"check_s\":{check_s:.1},\"vram_projected_mib\":{},\"private_before_mb\":{:.1},\"private_idle_mb\":{:.1}}}",
        status.files,
        status.symbols,
        s.chunks,
        s.chunks as f64 / pass_s,
        vram.load(Ordering::SeqCst),
        mb(private_before),
        mb(private_idle)
    );
    drop(pipeline);
}

/// Private bytes of this process.
#[cfg(windows)]
fn memory() -> usize {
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
    c.PrivateUsage
}

#[cfg(not(windows))]
fn memory() -> usize {
    0
}

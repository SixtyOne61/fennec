//! Indexes the public headers of an engine build into a temporary database
//! and times it (ticket 13, `docs/performance.md`):
//!
//! `cargo run --release -p fennec-index --example index_engine -- <folder that contains Engine/> [name]...`
//!
//! Then reopens the database (frozen: nothing is scanned) and looks the
//! given names up, with the time each lookup takes.
use fennec_index::{Index, IndexOptions};
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let root = std::path::PathBuf::from(args.next().expect("folder that contains Engine/"));
    let names: Vec<String> = args.collect();
    let dir = std::env::temp_dir().join(format!("fennec-engine-{}", std::process::id()));
    let db = dir.join("engine.db");
    let threads = std::env::var("INDEX_THREADS")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(2);
    let options = IndexOptions {
        threads,
        ..Default::default()
    };

    let started = Instant::now();
    let index = Index::open_engine(&root, &db, options.clone(), |_| {}).expect("open");
    assert!(
        index.wait_until_ready(Duration::from_secs(1800)),
        "never ready"
    );
    let s = index.status();
    let built = started.elapsed();
    // The write-ahead log holds what is not checkpointed yet: count it.
    let size = |p: &std::path::Path| std::fs::metadata(p).map_or(0, |m| m.len());
    let db_mb = (size(&db) + size(&db.with_extension("db-wal"))) / (1024 * 1024);
    println!(
        "engine headers ({threads} threads): {built:?}, {} files, {} symbols, db {db_mb} MB",
        s.files, s.symbols,
    );
    drop(index);

    let started = Instant::now();
    let index = Index::open_engine(&root, &db, options, |_| {}).expect("reopen");
    assert!(
        index.wait_until_ready(Duration::from_secs(600)),
        "never ready"
    );
    let reopen = started.elapsed();
    println!(
        "reopen (frozen): ready after {reopen:?}, {} files parsed",
        index.parsed_in_last_run()
    );
    let mut slowest = Duration::ZERO;

    for name in names {
        let started = Instant::now();
        let hits = index.symbols_named(&name);
        let took = started.elapsed();
        slowest = slowest.max(took);
        println!("{name}: {} hits in {took:?}", hits.len());
        for h in hits.iter().take(3) {
            println!("    {}:{}", h.file, h.symbol.line);
        }
    }
    let started = Instant::now();
    let picker = index.symbol_picker();
    let snapshot = started.elapsed();
    println!("symbol snapshot: {} names in {snapshot:?}", picker.len());
    drop(picker);
    drop(index);
    let _ = std::fs::remove_dir_all(dir);
    // One line for `scripts/measure-perf.ps1 -Index`.
    println!(
        "JSON {{\"files\":{},\"symbols\":{},\"threads\":{threads},\"build_s\":{:.1},\"db_mb\":{db_mb},\"reopen_ms\":{:.1},\"lookup_ms\":{:.2},\"snapshot_ms\":{:.0}}}",
        s.files,
        s.symbols,
        built.as_secs_f64(),
        reopen.as_secs_f64() * 1000.0,
        slowest.as_secs_f64() * 1000.0,
        snapshot.as_secs_f64() * 1000.0,
    );
}

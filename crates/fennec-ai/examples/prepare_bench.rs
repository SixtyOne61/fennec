//! First pass of semantic search on a real project with the real model
//! (ticket 06): index, then embed every chunk, printing the progress.
//! `cargo run --release -p fennec-ai --example prepare_bench -- <project> [ai dir]`
//! The ai dir defaults to `%LOCALAPPDATA%\Fennec\ai` (the model must be
//! installed there); the vectors go to a temporary file.

use fennec_ai::{AiDir, EmbeddingPipeline, ModelServer, SemanticState, ServerEvent, ServerOptions};
use fennec_files::ProjectFiles;
use fennec_index::{Index, IndexOptions};
use std::sync::Arc;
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
    // `FENNEC_KEEP_VECTORS=1` keeps the vectors of the last run: only what
    // is missing or changed is embedded.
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
    let status = index.status();
    println!(
        "index: {} files, {} symbols in {:.1} s",
        status.files,
        status.symbols,
        t.elapsed().as_secs_f64()
    );

    let server = ModelServer::embeddings(dir, ServerOptions::default(), |e| {
        if let ServerEvent::Log(_, line) = e {
            println!("[llama-server] {line}");
        }
    });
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
    let secs = t.elapsed().as_secs_f64();
    let size = std::fs::metadata(tmp.join("vectors.db")).map_or(0, |m| m.len());
    println!(
        "first pass: {} chunks in {secs:.0} s ({:.0} chunks/s), {:.1} MB",
        s.chunks,
        s.chunks as f64 / secs,
        size as f64 / 1e6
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
    println!(
        "check with nothing to embed: {:.1} s",
        t.elapsed().as_secs_f64()
    );
    server.stop();
}

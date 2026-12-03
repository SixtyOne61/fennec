//! Bench of a semantic search scan (ticket 05, ADR-0009): 100,000 chunks of
//! 768 dimensions, target < 100 ms. Run in release:
//! `cargo run --release -p fennec-ai --example scan_bench [chunks]`

use fennec_ai::chunks::Chunk;
use fennec_ai::vectors::{EMBEDDING_DIMS, VectorStore, delete_files};
use std::time::Instant;

/// Deterministic pseudo-random unit vectors (xorshift), no extra crate.
fn vector(seed: &mut u64) -> Vec<f32> {
    let mut v: Vec<f32> = (0..EMBEDDING_DIMS)
        .map(|_| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            (*seed % 2001) as f32 / 1000.0 - 1.0
        })
        .collect();
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter_mut().for_each(|x| *x /= n);
    v
}

fn main() {
    let count: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(100_000);
    let path = std::env::temp_dir().join("fennec-scan-bench.db");
    delete_files(&path);
    let mut store = VectorStore::open(&path, "bench", EMBEDDING_DIMS).expect("open");
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let t = Instant::now();
    let mut done = 0;
    while done < count {
        let n = 1024.min(count - done);
        let items: Vec<(Chunk, Vec<f32>)> = (done..done + n)
            .map(|i| {
                let chunk = Chunk {
                    file: format!("Source/Module{}/File{}.cpp", i % 50, i % 9000),
                    start_line: (i % 900) as u32 + 1,
                    end_line: (i % 900) as u32 + 20,
                    name: format!("AClass{}::Method{i}", i % 3000),
                    kind: "method".into(),
                    text: String::new(),
                };
                (chunk, vector(&mut seed))
            })
            .collect();
        store.insert(&items).expect("insert");
        done += n;
    }
    let size = std::fs::metadata(&path).map_or(0, |m| m.len());
    println!(
        "{count} chunks written in {:.1} s, {:.1} MB on disk",
        t.elapsed().as_secs_f64(),
        size as f64 / 1e6
    );
    let mut times = Vec::new();
    for _ in 0..11 {
        let q = vector(&mut seed);
        let t = Instant::now();
        let hits = store.search(&q).expect("search");
        times.push(t.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(hits.len(), 50);
    }
    times.sort_by(f64::total_cmp);
    println!(
        "search: median {:.1} ms, min {:.1} ms, max {:.1} ms (target < 100 ms)",
        times[times.len() / 2],
        times[0],
        times[times.len() - 1]
    );
    drop(store);
    delete_files(&path);
}

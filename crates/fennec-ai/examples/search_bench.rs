//! Semantic queries on the vectors left by `prepare_bench` (ticket 07),
//! with the real model: results and time per query (spec target: 150 ms
//! with the model loaded).
//! `cargo run --release -p fennec-ai --example search_bench -- <project> [ai dir] [query...]`

use fennec_ai::chunks::Chunk;
use fennec_ai::pipeline::ChunkSource;
use fennec_ai::{AiDir, EmbeddingPipeline, ModelServer, ServerOptions};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// Reads files for the excerpts; never ready, so the worker does not touch
/// the store while the bench searches.
struct Files(PathBuf);

impl ChunkSource for Files {
    fn files(&self) -> Vec<String> {
        Vec::new()
    }
    fn chunks(&self, _: &str) -> Option<Vec<Chunk>> {
        None
    }
    fn is_ready(&self) -> bool {
        false
    }
    fn text(&self, file: &str) -> Option<String> {
        std::fs::read(self.0.join(file))
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }
}

const QUERIES: &[&str] = &[
    "where is the damage applied to a chimera",
    "sauvegarder les réglages du joueur",
    "spawn the player character when the level starts",
    "comment le matchmaking trouve une partie",
];

fn main() {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().expect("usage: search_bench <project> [ai dir]"));
    let dir = args
        .next()
        .map(AiDir::new)
        .or_else(AiDir::system)
        .expect("no ai dir");
    let extra: Vec<String> = args.collect();
    let store = std::env::temp_dir()
        .join("fennec-prepare-bench")
        .join("vectors.db");
    let server = ModelServer::embeddings(dir, ServerOptions::default(), |_| {});
    let pipeline = EmbeddingPipeline::start(
        Arc::new(Files(root)),
        Arc::new(server.clone()),
        &store,
        fennec_ai::EMBEDDING_MODEL.sha256,
        fennec_ai::vectors::EMBEDDING_DIMS,
        |_| {},
        || println!("the model is not installed"),
    )
    .expect("pipeline");
    println!("{} chunks", pipeline.status().chunks);
    let queries: Vec<&str> = if extra.is_empty() {
        QUERIES.to_vec()
    } else {
        extra.iter().map(String::as_str).collect()
    };
    let t = Instant::now();
    pipeline.search("warm up").expect("search");
    println!(
        "first query (model load): {:.0} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    for q in queries {
        let t = Instant::now();
        let hits = pipeline.search(q).expect("search");
        println!("\n{q}: {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
        for h in hits.iter().take(5) {
            println!(
                "  {:.3} {} ({}) {}:{}  | {}",
                h.score,
                h.name,
                h.kind,
                h.file,
                h.line,
                h.excerpt.first().map_or("", String::as_str)
            );
        }
    }
    server.stop();
}

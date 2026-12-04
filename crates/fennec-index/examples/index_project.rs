//! Indexes a project folder into a temporary database and times it; used by
//! `scripts/measure-perf.ps1` and to check the index on real projects:
//!
//! `cargo run --release -p fennec-index --example index_project -- <folder> [file:name[:qualifier]]...`
//!
//! Each lookup prints the candidates of go to definition and its duration.
//! A folder with a `.uproject` file is walked like Fennec walks an Unreal
//! project: its code folders only (`Source/`, `Plugins/`).
use fennec_files::ProjectFiles;
use fennec_index::{DefinitionQuery, Index, IndexOptions};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let root = std::path::PathBuf::from(args.next().expect("project folder"));
    let lookups: Vec<String> = args.collect();
    let dir = std::env::temp_dir().join(format!("fennec-index-{}", std::process::id()));
    let db = dir.join("project.db");
    let threads = std::env::var("INDEX_THREADS")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(2);
    let is_unreal = std::fs::read_dir(&root).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("uproject"))
        })
    });
    let options = IndexOptions {
        threads,
        code_roots: is_unreal.then(|| fennec_index::unreal_code_roots(&root)),
        ..Default::default()
    };

    // Folders to leave out, as in the setting `files.exclude`: INDEX_EXCLUDE=".claude/worktrees/,Saved/"
    let exclude: Vec<String> = std::env::var("INDEX_EXCLUDE")
        .map(|v| {
            v.split(',')
                .map(|g| g.trim().to_string())
                .filter(|g| !g.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let files = Arc::new(ProjectFiles::new(&root, &exclude, &[]));
    let started = Instant::now();
    let index = Index::open(files.clone(), &db, options.clone(), |_| {}).expect("open");
    assert!(
        index.wait_until_ready(Duration::from_secs(600)),
        "never ready"
    );
    let s = index.status();
    let full = started.elapsed();
    // The write-ahead log holds what is not checkpointed yet: count it.
    let size = |p: &std::path::Path| std::fs::metadata(p).map_or(0, |m| m.len());
    let db_kb = (size(&db) + size(&db.with_extension("db-wal"))) / 1024;
    println!(
        "full index ({threads} threads): {full:?}, {} files, {} symbols, db {db_kb} KB",
        s.files, s.symbols,
    );
    drop(index);

    // Second open: nothing changed.
    let started = Instant::now();
    let index = Index::open(files, &db, options, |_| {}).expect("reopen");
    assert!(
        index.wait_until_ready(Duration::from_secs(600)),
        "never ready"
    );
    let reopen = started.elapsed();
    println!(
        "reopen with an up-to-date index: ready after {reopen:?}, {} files parsed",
        index.parsed_in_last_run()
    );
    let mut slowest = Duration::ZERO;

    for l in lookups {
        let mut parts = l.splitn(3, ':');
        let (file, name, qualifier) = (
            parts.next().unwrap_or(""),
            parts.next().unwrap_or(""),
            parts.next().unwrap_or(""),
        );
        let started = Instant::now();
        let d = index.definitions(&DefinitionQuery {
            file,
            name,
            qualifier,
        });
        let took = started.elapsed();
        slowest = slowest.max(took);
        println!(
            "\n{name} (from {file}) in {took:?}, decisive: {}",
            d.decisive
        );
        for c in d.candidates.iter().take(5) {
            println!(
                "  {} {}:{} {} {}",
                c.symbol.kind.as_str(),
                c.file,
                c.symbol.line,
                c.symbol.qualified_name,
                if c.symbol.is_definition {
                    ""
                } else {
                    "(declaration)"
                }
            );
        }
        if d.candidates.len() > 5 {
            println!("  ... {} more", d.candidates.len() - 5);
        }
    }
    drop(index);
    let _ = std::fs::remove_dir_all(dir);
    // One line for `scripts/measure-perf.ps1 -Index`.
    println!(
        "\nJSON {{\"files\":{},\"symbols\":{},\"threads\":{threads},\"full_ms\":{:.0},\"db_kb\":{db_kb},\"reopen_ms\":{:.1},\"definition_ms\":{:.2}}}",
        s.files,
        s.symbols,
        full.as_secs_f64() * 1000.0,
        reopen.as_secs_f64() * 1000.0,
        slowest.as_secs_f64() * 1000.0,
    );
}

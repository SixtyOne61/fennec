//! Times a text search: `cargo run --release -p fennec-files --example
//! text_search -- <project root> <pattern> [--regex] [--case] [--word]`.
//! `INCLUDE` / `EXCLUDE` (comma-separated globs) fill the glob fields.
//! The first search walks the project into its file list (default fuzzy
//! excludes, as in the app); the same search runs a second time on the list
//! already built. Prints, for each, the time to the first file with matches
//! and the summary.

use fennec_files::{CancelToken, DEFAULT_FUZZY_EXCLUDES, ProjectFiles, SearchQuery, TextSearch};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(root), Some(pattern)) = (args.first(), args.get(1)) else {
        eprintln!("usage: text_search <root> <pattern> [--regex] [--case] [--word]");
        std::process::exit(2);
    };
    let flag = |f: &str| args.iter().any(|a| a == f);
    let root = PathBuf::from(root);
    let query = SearchQuery {
        pattern: pattern.clone(),
        regex: flag("--regex"),
        match_case: flag("--case"),
        whole_word: flag("--word"),
        include: std::env::var("INCLUDE").ok().into_iter().collect(),
        exclude: std::env::var("EXCLUDE").ok().into_iter().collect(),
    };
    let fuzzy: Vec<String> = DEFAULT_FUZZY_EXCLUDES
        .iter()
        .map(|s| s.to_string())
        .collect();
    let files = ProjectFiles::new(&root, &[], &fuzzy);
    let search = TextSearch::new(&root, &query).expect("query");
    for run in ["first (walks the list)", "second (list built)"] {
        let started = Instant::now();
        let first = OnceLock::new();
        let summary = search.run(&files, &CancelToken::new(), &|_| {
            let _ = first.set(started.elapsed());
        });
        println!("{run}: first result: {:?}", first.get());
        println!("{run}: {summary:?}");
    }
}

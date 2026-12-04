//! Parses every C++ file under a folder and reports counts and time:
//! `cargo run --release -p fennec-index --example parse_dir -- <folder>`.
use std::path::Path;
use std::time::Instant;

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if !matches!(
                name.as_str(),
                "Binaries" | "Intermediate" | "Saved" | "DerivedDataCache" | ".git" | ".claude"
            ) {
                walk(&p, out);
            }
        } else if matches!(
            p.extension().and_then(|x| x.to_str()),
            Some("h" | "hpp" | "hh" | "hxx" | "inl" | "c" | "cc" | "cpp" | "cxx")
        ) {
            out.push(p);
        }
    }
}

fn main() {
    let root = std::env::args().nth(1).expect("folder");
    let mut files = Vec::new();
    walk(Path::new(&root), &mut files);
    let started = Instant::now();
    let sources: Vec<String> = files
        .iter()
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .collect();
    let read = started.elapsed();
    let bytes: usize = sources.iter().map(String::len).sum();
    let started = Instant::now();
    let masked: Vec<String> = sources.iter().map(|s| fennec_index::mask(s, &[])).collect();
    let mask = started.elapsed();
    drop(masked);
    let started = Instant::now();
    let (mut symbols, mut includes) = (0, 0);
    for src in &sources {
        let parsed = fennec_index::parse_cpp(src, &[]);
        symbols += parsed.symbols.len();
        includes += parsed.includes.len();
    }
    println!(
        "{} files, {} MB, {symbols} symbols, {includes} includes; read {read:?}, mask {mask:?}, mask+parse+extract {:?}",
        files.len(),
        bytes / 1_000_000,
        started.elapsed()
    );
    let biggest = sources.iter().map(String::len).max().unwrap_or(0);
    println!("biggest file: {} KB", biggest / 1000);
}

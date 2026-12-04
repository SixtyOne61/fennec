//! Explanations on a real project with the real LLM (ticket 13): the model
//! load, then symbols, files and errors explained in French, with the time
//! to first token and the tokens per second of each answer. Ends with one
//! `JSON {...}` line for `scripts/measure-perf.ps1 -Explain`.
//! `cargo run --release -p fennec-ai --example explain_bench -- <project> [ai dir]`
//!
//! The ai dir defaults to `%LOCALAPPDATA%\Fennec\ai` (the LLM must be
//! installed there); the index goes to a temporary folder. The targets are
//! picked in the index (definitions of common Unreal overrides, their files,
//! and a compiler and a linker error made up at their location), so nothing
//! of the project is written here. The answers are not printed: they quote
//! the project's code.

use fennec_ai::explain::{Backend, CancelToken, Explainer, Lang, ProjectCode, Target, build};
use fennec_ai::{AiDir, ModelServer, ServerEvent, ServerOptions};
use fennec_files::ProjectFiles;
use fennec_index::{Index, IndexOptions, SymbolHit, SymbolKind};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Overrides most Unreal projects define, in this order of preference.
const NAMES: &[&str] = &[
    "BeginPlay",
    "Tick",
    "EndPlay",
    "GetLifetimeReplicatedProps",
    "SetupPlayerInputComponent",
    "Initialize",
];
/// Symbols explained; files and errors are taken from the first two.
const SYMBOLS: usize = 4;

struct Task {
    label: String,
    target: Target,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args
        .next()
        .expect("usage: explain_bench <project> [ai dir]");
    let dir = args
        .next()
        .map(AiDir::new)
        .or_else(AiDir::system)
        .expect("no ai dir");
    let tmp = std::env::temp_dir().join("fennec-explain-bench");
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
    let tasks = tasks(&index, &files);
    assert!(!tasks.is_empty(), "no target found in the project");
    let code = ProjectCode::new(files, index);
    let private_before = memory();

    // "projected to use 4013 MiB of device memory" when it fits the model.
    let vram = Arc::new(AtomicU64::new(0));
    let server = {
        let vram = vram.clone();
        ModelServer::llm(dir, ServerOptions::default(), move |e| {
            if let ServerEvent::Log(_, line) = e
                && let Some(mib) = line
                    .split("projected to use ")
                    .nth(1)
                    .and_then(|r| r.split(' ').next())
                    .and_then(|n| n.parse().ok())
            {
                vram.store(mib, Ordering::SeqCst);
            }
        })
    };
    let t = Instant::now();
    server
        .ensure()
        .expect("the LLM is not installed or did not start");
    let load_ms = t.elapsed().as_secs_f64() * 1000.0;
    println!("model load: {load_ms:.0} ms");

    let explainer = Explainer::new(Backend::Local(server.clone()));
    let mut first_ms = Vec::new();
    let mut rates = Vec::new();
    let mut prompt_chars = Vec::new();
    for task in &tasks {
        let context = match build(&code, &task.target) {
            Ok(c) => c,
            Err(e) => {
                println!("{}: no context ({e})", task.label);
                continue;
            }
        };
        let start = Instant::now();
        let mut first = None;
        let mut pieces = 0u32;
        explainer
            .explain(&context, Lang::Fr, &CancelToken::default(), &mut |_| {
                pieces += 1;
                first.get_or_insert_with(Instant::now);
            })
            .expect("explain");
        let end = Instant::now();
        let Some(first) = first else {
            println!("{}: empty answer", task.label);
            continue;
        };
        let ttft = (first - start).as_secs_f64() * 1000.0;
        // `llama-server` sends one event per token.
        let rate = f64::from(pieces.saturating_sub(1)) / (end - first).as_secs_f64().max(1e-3);
        println!(
            "{}: context {} chars{}, first token {ttft:.0} ms, {pieces} tokens at {rate:.0} tokens/s",
            task.label,
            context.text.chars().count(),
            if context.truncated { " (cut)" } else { "" }
        );
        first_ms.push(ttft);
        rates.push(rate);
        prompt_chars.push(context.text.chars().count() as f64);
    }
    assert!(!first_ms.is_empty(), "no answer");

    // What Fennec keeps once the model is unloaded: the explainer idle.
    server.stop();
    std::thread::sleep(Duration::from_secs(2));
    let private_idle = memory();
    let mb = |b: usize| b as f64 / (1024.0 * 1024.0);
    println!(
        "JSON {{\"tasks\":{},\"load_ms\":{load_ms:.0},\"first_token_ms\":{:.0},\"first_token_max_ms\":{:.0},\"tokens_per_s\":{:.0},\"tokens_per_s_min\":{:.0},\"context_chars\":{:.0},\"vram_projected_mib\":{},\"private_before_mb\":{:.1},\"private_idle_mb\":{:.1}}}",
        first_ms.len(),
        median(&mut first_ms),
        first_ms[first_ms.len() - 1],
        median(&mut rates),
        rates[0],
        median(&mut prompt_chars),
        vram.load(Ordering::SeqCst),
        mb(private_before),
        mb(private_idle)
    );
}

/// Sorts `v` and returns its median.
fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Definitions of common overrides in the project's `.cpp` files (10 to 200
/// lines), their files, and an error at each of the first two.
fn tasks(index: &Index, files: &ProjectFiles) -> Vec<Task> {
    let mut picked: Vec<SymbolHit> = Vec::new();
    for name in NAMES {
        let mut hits: Vec<SymbolHit> = index
            .symbols_named(name)
            .into_iter()
            .filter(|h| {
                let lines = h.symbol.end_line.saturating_sub(h.symbol.line);
                !h.engine
                    && h.symbol.is_definition
                    && matches!(h.symbol.kind, SymbolKind::Function | SymbolKind::Method)
                    && h.file.ends_with(".cpp")
                    && (10..=200).contains(&lines)
            })
            .collect();
        hits.sort_by(|a, b| a.file.cmp(&b.file));
        if let Some(h) = hits.into_iter().next() {
            picked.push(h);
        }
        if picked.len() == SYMBOLS {
            break;
        }
    }
    let mut tasks: Vec<Task> = picked
        .iter()
        .enumerate()
        .map(|(i, h)| Task {
            label: format!("symbol {}", i + 1),
            target: Target::Symbol {
                file: h.file.clone(),
                line: h.symbol.line,
            },
        })
        .collect();
    for (i, h) in picked.iter().take(2).enumerate() {
        tasks.push(Task {
            label: format!("file {}", i + 1),
            target: Target::File {
                file: h.file.clone(),
            },
        });
    }
    if let Some(h) = picked.first() {
        let path = files.root().join(&h.file);
        tasks.push(Task {
            label: "compiler error".into(),
            target: Target::Error {
                message: format!(
                    "{}({}): error C2065: 'Owner': undeclared identifier",
                    path.display(),
                    h.symbol.line + 3
                ),
            },
        });
    }
    if let Some(h) = picked.get(1) {
        let class = h.symbol.container.rsplit("::").next().unwrap_or("");
        tasks.push(Task {
            label: "linker error".into(),
            target: Target::Error {
                message: format!(
                    "error LNK2019: unresolved external symbol \"public: virtual void __cdecl {class}::{}(void)\" referenced in function \"public: void __cdecl {class}::Start(void)\"",
                    h.symbol.name
                ),
            },
        });
    }
    tasks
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

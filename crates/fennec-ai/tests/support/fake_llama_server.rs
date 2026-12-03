//! A stand-in for `llama-server` in the runtime tests. Its behavior comes
//! from the content of the "model" file (`-m`): `ok`, `fail` (exits during
//! load), `crash_on_embed`, `never_ready`. It writes its command line next
//! to the model (`<model>.args`) and checks the key read from
//! `--api-key-file`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let model = arg(&args, "-m").expect("-m");
    let port: u16 = arg(&args, "--port").expect("--port").parse().unwrap();
    let key =
        std::fs::read_to_string(arg(&args, "--api-key-file").expect("--api-key-file")).unwrap();
    std::fs::write(format!("{model}.args"), args.join("\n")).unwrap();
    let mode = std::fs::read_to_string(&model).unwrap_or_default();
    let mode = mode.trim();

    eprintln!(
        "llama_params_fit: fitting params to device memory, target margin {} MiB",
        arg(&args, "--fit-target").unwrap_or_default()
    );
    if mode == "fail" {
        eprintln!("error: failed to load model '{model}'");
        std::process::exit(1);
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let started = Instant::now();
    eprintln!("load_tensors: offloaded 25/25 layers to GPU");
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            continue;
        }
        let mut length = 0;
        let mut auth = String::new();
        loop {
            let mut h = String::new();
            if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    length = v.trim().parse().unwrap_or(0);
                } else if k.eq_ignore_ascii_case("authorization") {
                    auth = v.trim().to_string();
                }
            }
        }
        let mut body = vec![0; length];
        let _ = reader.read_exact(&mut body);
        let loading = mode == "never_ready" || started.elapsed() < Duration::from_millis(300);
        let (status, reply) = if line.starts_with("GET /health") {
            if loading {
                (
                    "503 Service Unavailable",
                    r#"{"error":"loading"}"#.to_string(),
                )
            } else {
                ("200 OK", r#"{"status":"ok"}"#.to_string())
            }
        } else if line.starts_with("POST /v1/embeddings") {
            if auth != format!("Bearer {key}") {
                ("401 Unauthorized", r#"{"error":"bad key"}"#.to_string())
            } else if mode == "crash_on_embed" {
                std::process::exit(3);
            } else {
                eprintln!("srv  log_server_r: request: POST /v1/embeddings 127.0.0.1 200");
                let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
                let n = body["input"].as_array().map_or(0, Vec::len);
                // Reversed on purpose: the client must sort by index.
                let data: Vec<_> = (0..n)
                    .rev()
                    .map(|i| serde_json::json!({ "index": i, "embedding": [1.0, i as f64] }))
                    .collect();
                ("200 OK", serde_json::json!({ "data": data }).to_string())
            }
        } else {
            ("404 Not Found", "{}".to_string())
        };
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
            reply.len()
        );
    }
}

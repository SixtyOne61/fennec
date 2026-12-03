//! A tiny local HTTP server for the download tests: no real download.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct Behavior {
    /// Answer 200 with the whole body even when a range is asked.
    pub ignore_range: bool,
    /// Close the connection after this many body bytes (first request only).
    pub cut_after: Option<usize>,
}

pub struct TestServer {
    pub base: String,
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    pub behavior: Arc<Mutex<Behavior>>,
    requests: Arc<AtomicUsize>,
    /// `Range` header of each request, in order (`None` when absent).
    pub ranges: Arc<Mutex<Vec<Option<String>>>>,
}

impl TestServer {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let files = Arc::new(Mutex::new(HashMap::<String, Vec<u8>>::new()));
        let behavior = Arc::new(Mutex::new(Behavior::default()));
        let requests = Arc::new(AtomicUsize::new(0));
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let (f, b, r, rg) = (
            files.clone(),
            behavior.clone(),
            requests.clone(),
            ranges.clone(),
        );
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
                let mut range = None;
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
                        break;
                    }
                    if let Some((k, v)) = h.split_once(':')
                        && k.eq_ignore_ascii_case("range")
                    {
                        range = Some(v.trim().to_string());
                    }
                }
                let n = r.fetch_add(1, Ordering::SeqCst);
                rg.lock().unwrap().push(range.clone());
                let behavior = b.lock().unwrap().clone();
                let Some(body) = f.lock().unwrap().get(&path).cloned() else {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    continue;
                };
                let start = range.filter(|_| !behavior.ignore_range).and_then(|r| {
                    r.strip_prefix("bytes=")?
                        .strip_suffix('-')?
                        .parse::<usize>()
                        .ok()
                });
                let (head, slice) = match start {
                    Some(s) if s >= body.len() => (
                        format!(
                            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            body.len()
                        ),
                        &body[0..0],
                    ),
                    Some(s) => (
                        format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {s}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len() - 1,
                            body.len(),
                            body.len() - s
                        ),
                        &body[s..],
                    ),
                    None => (
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        ),
                        &body[..],
                    ),
                };
                let _ = stream.write_all(head.as_bytes());
                let slice = match behavior.cut_after {
                    Some(cut) if n == 0 => &slice[..cut.min(slice.len())],
                    _ => slice,
                };
                let _ = stream.write_all(slice);
                let _ = stream.flush();
            }
        });
        Self {
            base,
            files,
            behavior,
            requests,
            ranges,
        }
    }

    /// Serves `body` at `path`; returns its URL.
    pub fn serve(&self, path: &str, body: Vec<u8>) -> String {
        self.files.lock().unwrap().insert(path.to_string(), body);
        format!("{}{path}", self.base)
    }

    pub fn requests(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }
}

/// Lowercase hex SHA-256 of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A zip holding `files` (name, content), deflated.
pub fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, content) in files {
            w.start_file(*name, opts).unwrap();
            w.write_all(content).unwrap();
        }
        w.finish().unwrap();
    }
    cursor.into_inner()
}

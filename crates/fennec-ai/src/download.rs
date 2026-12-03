//! One download: resumed with an HTTP range when a `.part` file is left
//! over, checked against its SHA-256 before it gets its final name, and the
//! zip extraction of the server build.

use crate::layout::{COMPLETE_MARKER, EXTRACTING_SUFFIX, PART_SUFFIX};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("cancelled")]
    Cancelled,
    #[error("{0}: the download does not match its checksum and was deleted")]
    HashMismatch(String),
    #[error("{file}: the server answered {status}")]
    Http { file: String, status: u16 },
    #[error("{file}: the download stopped before the end, it will resume")]
    Incomplete { file: String },
    #[error("{file}: {source}")]
    Network {
        file: String,
        #[source]
        source: reqwest::Error,
    },
    #[error("{file}: {source}")]
    Io {
        file: String,
        #[source]
        source: io::Error,
    },
    #[error("{file}: cannot extract it: {message}")]
    Extract { file: String, message: String },
}

/// What to download and how to check it.
#[derive(Debug, Clone, Copy)]
pub struct Target<'a> {
    pub url: &'a str,
    pub dest: &'a Path,
    pub size: u64,
    pub sha256: &'a str,
}

/// The HTTP client for the downloads: system proxy, rustls with the ring
/// provider (the one the updater installs too).
pub fn client() -> Result<reqwest::blocking::Client, reqwest::Error> {
    builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(60))
        .build()
}

/// The HTTP client for a local `llama-server`: never through a proxy, no
/// timeout by default (each request sets its own).
pub fn local_client() -> Result<reqwest::blocking::Client, reqwest::Error> {
    builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .timeout(None)
        .build()
}

fn builder() -> reqwest::blocking::ClientBuilder {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        // Fails only if another thread installed one first: fine either way.
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    reqwest::blocking::Client::builder().user_agent(concat!("Fennec/", env!("CARGO_PKG_VERSION")))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// The `.part` file of a download in progress.
pub fn part_path(dest: &Path) -> PathBuf {
    with_suffix(dest, PART_SUFFIX)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Downloads `target` to its `dest`, resuming a `.part` file left by an
/// interrupted download. `progress` gets the bytes on disk so far;
/// `should_stop` is polled between reads (cancel keeps the `.part`).
pub fn download(
    client: &reqwest::blocking::Client,
    target: Target<'_>,
    should_stop: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(u64),
) -> Result<(), DownloadError> {
    let name = file_name(target.dest);
    let io_err = |source| DownloadError::Io {
        file: name.clone(),
        source,
    };
    let part = part_path(target.dest);
    if let Some(dir) = part.parent() {
        fs::create_dir_all(dir).map_err(io_err)?;
    }
    let mut have = fs::metadata(&part).map_or(0, |m| m.len());
    if have > target.size {
        fs::remove_file(&part).map_err(io_err)?;
        have = 0;
    }
    progress(have);

    // A second attempt, without a range, if the server refused the first.
    let mut attempts = 0;
    while have < target.size {
        attempts += 1;
        let mut request = client.get(target.url);
        if have > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={have}-"));
        }
        let mut response = request.send().map_err(|source| DownloadError::Network {
            file: name.clone(),
            source,
        })?;
        let status = response.status().as_u16();
        let resumed = status == 206 && content_range_start(&response) == Some(have);
        let mut out = match status {
            206 if resumed => OpenOptions::new()
                .append(true)
                .open(&part)
                .map_err(io_err)?,
            // The whole file: start over.
            200 => {
                have = 0;
                File::create(&part).map_err(io_err)?
            }
            // Range refused, or not the one asked for: once more from zero.
            206 | 416 if attempts < 2 => {
                drop(response);
                fs::remove_file(&part).map_err(io_err)?;
                have = 0;
                continue;
            }
            _ => return Err(DownloadError::Http { file: name, status }),
        };
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            if should_stop() {
                out.flush().map_err(io_err)?;
                return Err(DownloadError::Cancelled);
            }
            let n = match response.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break, // a dropped connection: resumed next time
            };
            out.write_all(&buf[..n]).map_err(io_err)?;
            have += n as u64;
            progress(have);
            if have > target.size {
                break;
            }
        }
        out.flush().map_err(io_err)?;
        if have < target.size {
            return Err(DownloadError::Incomplete { file: name });
        }
    }

    if have != target.size || !hash_matches(&part, target.sha256).map_err(io_err)? {
        let _ = fs::remove_file(&part);
        return Err(DownloadError::HashMismatch(name));
    }
    if target.dest.exists() {
        fs::remove_file(target.dest).map_err(io_err)?;
    }
    fs::rename(&part, target.dest).map_err(io_err)
}

/// Start of a `Content-Range: bytes <start>-<end>/<size>` header.
fn content_range_start(response: &reqwest::blocking::Response) -> Option<u64> {
    let value = response
        .headers()
        .get(reqwest::header::CONTENT_RANGE)?
        .to_str()
        .ok()?;
    value
        .strip_prefix("bytes ")?
        .split('-')
        .next()?
        .trim()
        .parse()
        .ok()
}

fn hash_matches(path: &Path, expected: &str) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let hex: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(hex.eq_ignore_ascii_case(expected))
}

/// Extracts `zip` into `dest` through a `.extracting` folder renamed once
/// complete (with its marker), then deletes the zip. A folder left by an
/// interrupted extraction is deleted first.
pub fn extract(
    zip: &Path,
    dest: &Path,
    should_stop: &dyn Fn() -> bool,
) -> Result<(), DownloadError> {
    let name = file_name(zip);
    let io_err = |source| DownloadError::Io {
        file: name.clone(),
        source,
    };
    let tmp = with_suffix(dest, EXTRACTING_SUFFIX);
    for stale in [&tmp, &dest.to_path_buf()] {
        if stale.exists() {
            fs::remove_dir_all(stale).map_err(io_err)?;
        }
    }
    let result = extract_into(zip, &tmp, should_stop);
    if result.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    result?;
    fs::rename(&tmp, dest).map_err(io_err)?;
    fs::remove_file(zip).map_err(io_err)
}

fn extract_into(
    zip: &Path,
    tmp: &Path,
    should_stop: &dyn Fn() -> bool,
) -> Result<(), DownloadError> {
    let name = file_name(zip);
    let io_err = |source| DownloadError::Io {
        file: name.clone(),
        source,
    };
    let extract_err = |message: String| DownloadError::Extract {
        file: name.clone(),
        message,
    };
    fs::create_dir_all(tmp).map_err(io_err)?;
    let mut archive = zip::ZipArchive::new(File::open(zip).map_err(io_err)?)
        .map_err(|e| extract_err(e.to_string()))?;
    for i in 0..archive.len() {
        if should_stop() {
            return Err(DownloadError::Cancelled);
        }
        let mut entry = archive
            .by_index(i)
            .map_err(|e| extract_err(e.to_string()))?;
        // Never outside the folder (`..`, absolute paths).
        let Some(relative) = entry.enclosed_name() else {
            return Err(extract_err(format!("unsafe path {}", entry.name())));
        };
        let out = tmp.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&out).map_err(io_err)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(io_err)?;
        }
        let mut file = File::create(&out).map_err(io_err)?;
        io::copy(&mut entry, &mut file).map_err(io_err)?;
    }
    File::create(tmp.join(COMPLETE_MARKER)).map_err(io_err)?;
    Ok(())
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;

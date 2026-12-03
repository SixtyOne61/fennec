use super::*;
use crate::test_server::{TestServer, sha256_hex, zip_of};

fn body(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 % 251) as u8).collect()
}

fn never() -> bool {
    false
}

#[test]
fn a_download_is_checked_then_renamed() {
    let server = TestServer::start();
    let data = body(1_000_000);
    let url = server.serve("/model.gguf", data.clone());
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("models").join("model.gguf");
    let mut last = 0;
    let target = Target {
        url: &url,
        dest: &dest,
        size: data.len() as u64,
        sha256: &sha256_hex(&data),
    };
    download(&client().unwrap(), target, &never, &mut |n| last = n).unwrap();
    assert_eq!(fs::read(&dest).unwrap(), data);
    assert_eq!(last, data.len() as u64);
    assert!(!part_path(&dest).exists());
}

#[test]
fn a_hash_mismatch_deletes_the_file() {
    let server = TestServer::start();
    let data = body(10_000);
    let url = server.serve("/m", data.clone());
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("m");
    let wrong = sha256_hex(b"something else");
    let target = Target {
        url: &url,
        dest: &dest,
        size: data.len() as u64,
        sha256: &wrong,
    };
    let err = download(&client().unwrap(), target, &never, &mut |_| {}).unwrap_err();
    assert!(matches!(err, DownloadError::HashMismatch(_)), "{err}");
    assert!(!dest.exists() && !part_path(&dest).exists());
}

#[test]
fn an_interrupted_download_resumes_with_a_range() {
    let server = TestServer::start();
    let data = body(500_000);
    let url = server.serve("/m", data.clone());
    server.behavior.lock().unwrap().cut_after = Some(200_000);
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("m");
    let sha = sha256_hex(&data);
    let target = Target {
        url: &url,
        dest: &dest,
        size: data.len() as u64,
        sha256: &sha,
    };
    let c = client().unwrap();
    let err = download(&c, target, &never, &mut |_| {}).unwrap_err();
    assert!(matches!(err, DownloadError::Incomplete { .. }), "{err}");
    assert_eq!(fs::metadata(part_path(&dest)).unwrap().len(), 200_000);

    download(&c, target, &never, &mut |_| {}).unwrap();
    assert_eq!(fs::read(&dest).unwrap(), data);
    let ranges = server.ranges.lock().unwrap().clone();
    assert_eq!(ranges, [None, Some("bytes=200000-".to_string())]);
}

#[test]
fn a_server_without_ranges_restarts_cleanly() {
    let server = TestServer::start();
    let data = body(300_000);
    let url = server.serve("/m", data.clone());
    server.behavior.lock().unwrap().ignore_range = true;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("m");
    fs::write(part_path(&dest), &data[..1000]).unwrap();
    let sha = sha256_hex(&data);
    let target = Target {
        url: &url,
        dest: &dest,
        size: data.len() as u64,
        sha256: &sha,
    };
    download(&client().unwrap(), target, &never, &mut |_| {}).unwrap();
    assert_eq!(fs::read(&dest).unwrap(), data);
}

#[test]
fn a_part_already_complete_is_only_checked() {
    let server = TestServer::start();
    let data = body(4_000);
    let url = server.serve("/m", data.clone());
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("m");
    fs::write(part_path(&dest), &data).unwrap();
    let sha = sha256_hex(&data);
    let target = Target {
        url: &url,
        dest: &dest,
        size: data.len() as u64,
        sha256: &sha,
    };
    download(&client().unwrap(), target, &never, &mut |_| {}).unwrap();
    assert_eq!(server.requests(), 0);
    assert!(dest.exists());
}

#[test]
fn cancel_keeps_the_part_for_later() {
    let server = TestServer::start();
    let data = body(2_000_000);
    let url = server.serve("/m", data.clone());
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("m");
    let sha = sha256_hex(&data);
    let target = Target {
        url: &url,
        dest: &dest,
        size: data.len() as u64,
        sha256: &sha,
    };
    let seen = std::cell::Cell::new(0u64);
    let stop = || seen.get() > 0;
    let err = download(&client().unwrap(), target, &stop, &mut |n| seen.set(n)).unwrap_err();
    assert!(matches!(err, DownloadError::Cancelled));
    assert!(part_path(&dest).exists() && !dest.exists());
}

#[test]
fn http_errors_are_reported() {
    let server = TestServer::start();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("m");
    let url = format!("{}/missing", server.base);
    let target = Target {
        url: &url,
        dest: &dest,
        size: 10,
        sha256: &sha256_hex(b""),
    };
    let err = download(&client().unwrap(), target, &never, &mut |_| {}).unwrap_err();
    assert!(
        matches!(err, DownloadError::Http { status: 404, .. }),
        "{err}"
    );
}

#[test]
fn extraction_goes_through_a_temporary_folder() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("server.zip");
    fs::write(
        &zip,
        zip_of(&[("llama-server.exe", b"exe"), ("ggml.dll", b"dll")]),
    )
    .unwrap();
    let dest = dir.path().join("b1");
    // Left by an interrupted extraction: replaced.
    fs::create_dir_all(with_suffix(&dest, EXTRACTING_SUFFIX)).unwrap();
    fs::write(with_suffix(&dest, EXTRACTING_SUFFIX).join("junk"), b"").unwrap();
    extract(&zip, &dest, &never).unwrap();
    assert_eq!(fs::read(dest.join("llama-server.exe")).unwrap(), b"exe");
    assert!(dest.join(COMPLETE_MARKER).is_file());
    assert!(!with_suffix(&dest, EXTRACTING_SUFFIX).exists());
    assert!(!zip.exists(), "the zip is deleted once extracted");
}

#[test]
fn an_unsafe_zip_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("evil.zip");
    fs::write(&zip, zip_of(&[("../outside.txt", b"x")])).unwrap();
    let dest = dir.path().join("inner").join("b1");
    let err = extract(&zip, &dest, &never).unwrap_err();
    assert!(matches!(err, DownloadError::Extract { .. }), "{err}");
    assert!(!dir.path().join("inner").join("outside.txt").exists());
    assert!(!dest.exists());
}

use super::*;
use crate::layout::COMPLETE_MARKER;
use crate::test_server::{TestServer, sha256_hex, zip_of};

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// A server build and a model served by `server`; `version` names the build.
fn assets(server: &TestServer, version: &'static str, model: &[u8]) -> &'static [Asset] {
    let zip = zip_of(&[("llama-server.exe", b"exe"), ("ggml.dll", b"dll")]);
    let zip_name = leak(format!("llama-{version}.zip"));
    let server_asset = Asset {
        id: "llama-server",
        file_name: zip_name,
        url: leak(server.serve(&format!("/{zip_name}"), zip.clone())),
        sha256: leak(sha256_hex(&zip)),
        size: zip.len() as u64,
        kind: AssetKind::Zip { dir: version },
        needed_by: &[Feature::SemanticSearch, Feature::Explanations],
    };
    let model_name = leak(format!("embed-{version}.gguf"));
    let model_asset = Asset {
        id: "embedding-model",
        file_name: model_name,
        url: leak(server.serve(&format!("/{model_name}"), model.to_vec())),
        sha256: leak(sha256_hex(model)),
        size: model.len() as u64,
        kind: AssetKind::Model,
        needed_by: &[Feature::SemanticSearch],
    };
    Box::leak(vec![server_asset, model_asset].into_boxed_slice())
}

fn wanted(features: &[Feature]) -> Wanted {
    Wanted {
        module: true,
        features: features.iter().copied().collect(),
        external_explanations: false,
    }
}

fn installer(dir: &Path, assets: &'static [Asset]) -> (Installer, Arc<Mutex<Vec<InstallStatus>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    let i = Installer::new(AiDir::new(dir.join("ai")), assets, move |st| {
        s.lock().unwrap().push(st)
    });
    (i, seen)
}

fn wait(i: &Installer) {
    let t = Instant::now();
    while i.busy() {
        assert!(
            t.elapsed() < Duration::from_secs(20),
            "install never finished"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Lays out an installed build and model, plus an older build, a stale
/// model and some vectors.
fn installed_tree(dir: &AiDir, assets: &[Asset]) {
    let bin = dir.installed_path(&assets[0]);
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("llama-server.exe"), b"exe").unwrap();
    fs::write(bin.join(COMPLETE_MARKER), b"").unwrap();
    fs::create_dir_all(dir.bin().join("b0001")).unwrap();
    fs::create_dir_all(dir.models()).unwrap();
    fs::write(
        dir.installed_path(&assets[1]),
        vec![7; assets[1].size as usize],
    )
    .unwrap();
    fs::write(dir.models().join("old-model.gguf"), b"old").unwrap();
    fs::write(dir.models().join("old-model.gguf.part"), b"o").unwrap();
    fs::create_dir_all(dir.vectors()).unwrap();
    fs::write(dir.vectors().join("0123.db"), b"vectors").unwrap();
}

#[test]
fn cleanup_keeps_only_what_the_checked_options_need() {
    let server = TestServer::start();
    let a = assets(&server, "b2", b"model-bytes");
    let tmp = tempfile::tempdir().unwrap();
    let dir = AiDir::new(tmp.path().join("ai"));

    installed_tree(&dir, a);
    assert!(cleanup(&dir, a, &wanted(&[Feature::SemanticSearch])).is_empty());
    assert!(dir.is_installed(&a[0]) && dir.is_installed(&a[1]));
    assert!(!dir.bin().join("b0001").exists(), "older build deleted");
    assert!(!dir.models().join("old-model.gguf").exists());
    assert!(!dir.models().join("old-model.gguf.part").exists());
    assert!(dir.vectors().join("0123.db").exists());

    // Semantic search unchecked, explanations on: the model and every
    // vector go, the shared server stays.
    cleanup(&dir, a, &wanted(&[Feature::Explanations]));
    assert!(dir.is_installed(&a[0]));
    assert!(!dir.installed_path(&a[1]).exists());
    assert!(!dir.vectors().exists());

    // No option left: the server goes too.
    installed_tree(&dir, a);
    cleanup(&dir, a, &wanted(&[]));
    assert!(!dir.installed_path(&a[0]).exists());
    assert!(!dir.installed_path(&a[1]).exists());

    // Module off: the whole folder.
    installed_tree(&dir, a);
    cleanup(&dir, a, &Wanted::default());
    assert!(!dir.root().exists());
}

#[test]
fn a_file_in_use_is_reported_then_deleted_later() {
    let server = TestServer::start();
    let a = assets(&server, "b2", b"m");
    let tmp = tempfile::tempdir().unwrap();
    let dir = AiDir::new(tmp.path().join("ai"));
    installed_tree(&dir, a);
    let model = dir.installed_path(&a[1]);
    // An open handle without delete sharing blocks the deletion on Windows.
    let handle = open_exclusive(&model);
    let failed = cleanup(&dir, a, &wanted(&[]));
    if handle.is_some() {
        assert_eq!(failed, std::slice::from_ref(&model));
        drop(handle);
    }
    assert!(cleanup(&dir, a, &wanted(&[])).is_empty());
    assert!(!model.exists());
}

#[cfg(windows)]
fn open_exclusive(path: &Path) -> Option<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .ok()
}

#[cfg(not(windows))]
fn open_exclusive(_: &Path) -> Option<fs::File> {
    None
}

#[test]
fn status_tells_what_is_ready_to_download_and_freed() {
    let server = TestServer::start();
    let a = assets(&server, "b2", &[1; 1000]);
    let tmp = tempfile::tempdir().unwrap();
    let dir = AiDir::new(tmp.path().join("ai"));

    let st = feature_status(&dir, a, &wanted(&[Feature::SemanticSearch]));
    let sem = &st[0];
    assert_eq!(sem.feature, Feature::SemanticSearch);
    assert!(sem.wanted && !sem.ready);
    assert_eq!(sem.to_download, a[0].size + 1000);
    assert_eq!(sem.frees, 0);
    assert!(!st[1].wanted && st[1].to_download == a[0].size);

    installed_tree(&dir, a);
    let st = feature_status(&dir, a, &wanted(&[Feature::SemanticSearch]));
    assert!(st[0].ready);
    assert_eq!(st[0].to_download, 0);
    // Server (3 + marker 0) + model + vectors.
    assert_eq!(st[0].frees, 3 + 1000 + 7);
    // With explanations on too, the shared server is not freed by
    // unchecking semantic search.
    let st = feature_status(
        &dir,
        a,
        &wanted(&[Feature::SemanticSearch, Feature::Explanations]),
    );
    assert_eq!(st[0].frees, 1000 + 7);
}

#[test]
fn checking_an_option_downloads_and_unchecking_it_cleans_up() {
    let server = TestServer::start();
    let a = assets(&server, "b2", &[3; 300_000]);
    let tmp = tempfile::tempdir().unwrap();
    let (i, seen) = installer(tmp.path(), a);

    i.sync(wanted(&[Feature::SemanticSearch]), true);
    wait(&i);
    let st = i.status();
    assert!(st.features[0].ready, "{st:?}");
    assert_eq!(st.error, None);
    assert!(i.dir().server_exe(&a[0]).unwrap().is_file());
    let seen = seen.lock().unwrap().clone();
    let last_progress = seen
        .iter()
        .filter_map(|s| s.progress.clone())
        .next_back()
        .unwrap();
    assert_eq!(last_progress.total, a[0].size + a[1].size);
    assert_eq!(seen.last().unwrap().progress, None);

    i.sync(wanted(&[]), false);
    wait(&i);
    assert!(!i.dir().installed_path(&a[1]).exists());
    assert!(!i.dir().installed_path(&a[0]).exists());

    i.sync(Wanted::default(), false);
    wait(&i);
    assert!(!i.dir().root().exists());
}

#[test]
fn nothing_happens_without_a_download_or_a_folder() {
    let server = TestServer::start();
    let a = assets(&server, "b2", b"m");
    let tmp = tempfile::tempdir().unwrap();
    let (i, seen) = installer(tmp.path(), a);
    i.sync(Wanted::default(), false);
    i.sync(wanted(&[Feature::SemanticSearch]), false);
    assert!(!i.busy());
    assert!(!i.dir().root().exists());
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(server.requests(), 0, "no network access");
}

#[test]
fn a_bad_download_is_reported_and_not_installed() {
    let server = TestServer::start();
    let good = assets(&server, "b2", b"model");
    let mut bad = good.to_vec();
    bad[1].sha256 = leak(sha256_hex(b"other"));
    let bad: &'static [Asset] = Box::leak(bad.into_boxed_slice());
    let tmp = tempfile::tempdir().unwrap();
    let (i, _) = installer(tmp.path(), bad);
    i.sync(wanted(&[Feature::SemanticSearch]), true);
    wait(&i);
    let st = i.status();
    assert!(!st.features[0].ready);
    assert!(st.error.unwrap().contains("checksum"));
    assert!(!i.dir().installed_path(&bad[1]).exists());
    assert!(!download::part_path(&i.dir().download_path(&bad[1])).exists());
}

#[test]
fn a_new_pinned_version_replaces_the_old_one() {
    let server = TestServer::start();
    let old = assets(&server, "b1", b"old model");
    let tmp = tempfile::tempdir().unwrap();
    let (i, _) = installer(tmp.path(), old);
    i.sync(wanted(&[Feature::SemanticSearch]), true);
    wait(&i);
    assert!(i.status().features[0].ready);

    // Next Fennec release: other build, other model.
    let new = assets(&server, "b2", b"new model");
    let (i, _) = installer(tmp.path(), new);
    // At startup: the old files go, nothing is downloaded yet.
    let requests = server.requests();
    i.sync(wanted(&[Feature::SemanticSearch]), false);
    wait(&i);
    assert!(!i.dir().installed_path(&old[0]).exists());
    assert!(!i.dir().installed_path(&old[1]).exists());
    assert_eq!(server.requests(), requests);
    let st = i.status();
    assert!(!st.features[0].ready && st.features[0].to_download > 0);
    // On next use: downloaded.
    i.sync(wanted(&[Feature::SemanticSearch]), true);
    wait(&i);
    assert!(i.status().features[0].ready);
}

#[test]
fn an_interrupted_extraction_is_redone() {
    let server = TestServer::start();
    let a = assets(&server, "b2", b"m");
    let tmp = tempfile::tempdir().unwrap();
    let (i, _) = installer(tmp.path(), a);
    // A build folder without its marker: extraction stopped half way.
    let bin = i.dir().installed_path(&a[0]);
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("llama-server.exe"), b"half").unwrap();
    i.sync(wanted(&[Feature::SemanticSearch]), true);
    wait(&i);
    assert!(i.status().features[0].ready);
    assert_eq!(fs::read(bin.join("llama-server.exe")).unwrap(), b"exe");
}

#[test]
fn explanations_on_a_custom_endpoint_need_no_file() {
    let options = |endpoint: &str| AiOptions {
        semantic_search: false,
        explanations: true,
        custom_endpoint: endpoint.into(),
        ..AiOptions::default()
    };
    // The pinned LLM: the option wants its files.
    let own = Wanted::from_options(true, &options(""));
    assert!(own.features.contains(&Feature::Explanations));
    assert!(!own.external_explanations);
    // A custom endpoint: nothing wanted, and the option reads as ready.
    let custom = Wanted::from_options(true, &options("http://localhost:11434"));
    assert!(custom.features.is_empty());
    assert!(custom.external_explanations);
    let server = TestServer::start();
    let a = assets(&server, "b1", b"m");
    let tmp = tempfile::tempdir().unwrap();
    let (i, _) = installer(tmp.path(), a);
    let status = feature_status(i.dir(), a, &custom);
    let explanations = status
        .iter()
        .find(|s| s.feature == Feature::Explanations)
        .unwrap();
    assert!(explanations.wanted && explanations.ready);
    assert_eq!((explanations.to_download, explanations.frees), (0, 0));
    // Module off: nothing is external.
    let off = Wanted::from_options(false, &options("http://localhost:11434"));
    assert!(!off.external_explanations);
    // The files of an unused LLM are cleaned up.
    let dir = i.dir();
    fs::create_dir_all(dir.models()).unwrap();
    fs::write(dir.models().join("old-llm.gguf"), b"x").unwrap();
    assert!(cleanup(dir, a, &custom).is_empty());
    assert!(!dir.models().join("old-llm.gguf").exists());
}

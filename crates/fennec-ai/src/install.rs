//! Install state of the `ai` module: what the checked options need, what is
//! on disk, downloads in the background and clean-up of what is no longer
//! needed (spec, "Install and clean-up").
//!
//! Every change goes through [`Installer::sync`]: one worker thread, started
//! for the request and gone once idle, first deletes what the options no
//! longer need, then (when asked to) downloads what they need and miss. A
//! newer request cancels the download in progress.

use crate::assets::{Asset, AssetKind, Feature, needed};
use crate::download::{self, DownloadError, Target};
use crate::layout::{AiDir, PART_SUFFIX, disk_size};
use crate::module::AiOptions;
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the user asked for: the module on or off, and its checked options.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    pub module: bool,
    pub features: BTreeSet<Feature>,
    /// Explanations are checked but go to a custom endpoint: nothing to
    /// download for them, so they are not in `features`.
    pub external_explanations: bool,
}

impl Wanted {
    pub fn from_options(module_enabled: bool, options: &AiOptions) -> Self {
        let mut features = BTreeSet::new();
        if module_enabled {
            if options.semantic_search {
                features.insert(Feature::SemanticSearch);
            }
            if options.explanations && options.custom_endpoint.is_empty() {
                features.insert(Feature::Explanations);
            }
        }
        Self {
            module: module_enabled,
            features,
            external_explanations: module_enabled
                && options.explanations
                && !options.custom_endpoint.is_empty(),
        }
    }

    fn list(&self) -> Vec<Feature> {
        self.features.iter().copied().collect()
    }
}

/// One option as the settings show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FeatureStatus {
    pub feature: Feature,
    /// Checked (and the module on).
    pub wanted: bool,
    /// Checked and every file it needs is present and verified.
    pub ready: bool,
    /// Bytes that unchecking it would free.
    pub frees: u64,
    /// Bytes still to download for it.
    pub to_download: u64,
}

/// A download in progress, over the whole run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Progress {
    /// Id of the asset being downloaded or extracted.
    pub asset: &'static str,
    pub done: u64,
    pub total: u64,
    /// `download`, `verify` or `extract`.
    pub step: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InstallStatus {
    pub features: Vec<FeatureStatus>,
    pub progress: Option<Progress>,
    /// Why the last run stopped, if it failed (not when cancelled).
    pub error: Option<String>,
    /// Files that could not be deleted yet (in use); retried at the next sync.
    pub pending_deletes: usize,
}

type Notify = Box<dyn Fn(InstallStatus) + Send + Sync>;

struct State {
    wanted: Wanted,
    /// The next request for the worker, if any.
    pending: Option<(Wanted, bool)>,
    running: bool,
    progress: Option<Progress>,
    error: Option<String>,
    pending_deletes: Vec<PathBuf>,
}

struct Shared {
    dir: AiDir,
    assets: &'static [Asset],
    state: Mutex<State>,
    /// Bumped by every request and by cancel: the worker stops its download
    /// when it no longer matches the one it started with.
    generation: AtomicU64,
    notify: Notify,
}

/// The install manager, shared by every window.
#[derive(Clone)]
pub struct Installer(Arc<Shared>);

impl Installer {
    pub fn new(
        dir: AiDir,
        assets: &'static [Asset],
        notify: impl Fn(InstallStatus) + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Shared {
            dir,
            assets,
            state: Mutex::new(State {
                wanted: Wanted::default(),
                pending: None,
                running: false,
                progress: None,
                error: None,
                pending_deletes: Vec::new(),
            }),
            generation: AtomicU64::new(0),
            notify: Box::new(notify),
        }))
    }

    pub fn dir(&self) -> &AiDir {
        &self.0.dir
    }

    /// Applies `wanted`: deletes what it no longer needs and, with
    /// `download`, fetches what it needs and misses. Returns at once; the
    /// work runs on a background thread, reported through `notify`.
    ///
    /// Without `download` and with no `ai` folder there is nothing to do:
    /// no thread, no file.
    pub fn sync(&self, wanted: Wanted, download: bool) {
        let mut state = self.0.state.lock().expect("ai install state");
        let unchanged = state.wanted == wanted;
        state.wanted = wanted.clone();
        if !download
            && (unchanged && state.running || !state.running && !self.0.dir.root().exists())
        {
            return;
        }
        // A newer request supersedes the current one (cancels its download).
        self.0.generation.fetch_add(1, Ordering::SeqCst);
        let download = download || state.pending.as_ref().is_some_and(|p| p.1 && p.0 == wanted);
        state.pending = Some((wanted, download));
        state.error = None;
        if !state.running {
            state.running = true;
            let shared = self.0.clone();
            std::thread::Builder::new()
                .name("fennec-ai-install".into())
                .spawn(move || worker(&shared))
                .expect("spawn the ai install thread");
        }
    }

    /// Stops the download in progress; its `.part` file stays for a resume.
    pub fn cancel(&self) {
        self.0.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// Whether a run is in progress.
    pub fn busy(&self) -> bool {
        self.0.state.lock().expect("ai install state").running
    }

    pub fn status(&self) -> InstallStatus {
        status_of(&self.0, &self.0.state.lock().expect("ai install state"))
    }
}

fn status_of(shared: &Shared, state: &State) -> InstallStatus {
    InstallStatus {
        features: feature_status(&shared.dir, shared.assets, &state.wanted),
        progress: state.progress.clone(),
        error: state.error.clone(),
        pending_deletes: state.pending_deletes.len(),
    }
}

fn notify(shared: &Shared) {
    let status = status_of(shared, &shared.state.lock().expect("ai install state"));
    (shared.notify)(status);
}

fn worker(shared: &Shared) {
    loop {
        let (wanted, download) = {
            let mut state = shared.state.lock().expect("ai install state");
            match state.pending.take() {
                Some(request) => request,
                None => {
                    state.running = false;
                    state.progress = None;
                    drop(state);
                    notify(shared);
                    return;
                }
            }
        };
        let generation = shared.generation.load(Ordering::SeqCst);
        let failed = cleanup(&shared.dir, shared.assets, &wanted);
        shared
            .state
            .lock()
            .expect("ai install state")
            .pending_deletes = failed;
        notify(shared);
        if download {
            let result = fetch_missing(shared, &wanted, generation);
            let mut state = shared.state.lock().expect("ai install state");
            state.progress = None;
            state.error = match result {
                Ok(()) | Err(DownloadError::Cancelled) => None,
                Err(e) => Some(e.to_string()),
            };
            drop(state);
            notify(shared);
        }
    }
}

/// Downloads (and extracts) every asset `wanted` needs and misses, in order.
fn fetch_missing(shared: &Shared, wanted: &Wanted, generation: u64) -> Result<(), DownloadError> {
    let missing: Vec<&Asset> = needed(shared.assets, &wanted.list())
        .into_iter()
        .filter(|a| !shared.dir.is_installed(a))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let total: u64 = missing.iter().map(|a| a.size).sum();
    let client = download::client().map_err(|source| DownloadError::Network {
        file: String::new(),
        source,
    })?;
    let should_stop = || shared.generation.load(Ordering::SeqCst) != generation;
    let set_progress = |p: Progress| {
        shared.state.lock().expect("ai install state").progress = Some(p);
        notify(shared);
    };
    let mut before = 0;
    for asset in missing {
        let dest = shared.dir.download_path(asset);
        let mut last = Instant::now() - Duration::from_secs(1);
        let target = Target {
            url: asset.url,
            dest: &dest,
            size: asset.size,
            sha256: asset.sha256,
        };
        // A zip downloaded and checked but not extracted yet is kept.
        let downloaded = fs::metadata(&dest).is_ok_and(|m| m.len() == asset.size);
        if !downloaded {
            download::download(&client, target, &should_stop, &mut |n| {
                // At most ten updates a second, and the last one.
                if n >= asset.size || last.elapsed() >= Duration::from_millis(100) {
                    last = Instant::now();
                    set_progress(Progress {
                        asset: asset.id,
                        done: before + n.min(asset.size),
                        total,
                        step: if n >= asset.size {
                            "verify"
                        } else {
                            "download"
                        },
                    });
                }
            })?;
        }
        if let AssetKind::Zip { .. } = asset.kind {
            set_progress(Progress {
                asset: asset.id,
                done: before + asset.size,
                total,
                step: "extract",
            });
            download::extract(&dest, &shared.dir.installed_path(asset), &should_stop)?;
        }
        before += asset.size;
    }
    Ok(())
}

/// Deletes what `wanted` does not need: the whole `ai` folder when the
/// module is off; otherwise other builds and models (older pinned versions
/// included) and the vectors when semantic search is off. Returns what
/// could not be deleted (a file in use).
pub fn cleanup(dir: &AiDir, assets: &[Asset], wanted: &Wanted) -> Vec<PathBuf> {
    let mut failed = Vec::new();
    if !wanted.module {
        remove(dir.root(), &mut failed);
        return failed;
    }
    let keep: Vec<&Asset> = assets
        .iter()
        .filter(|a| a.needed_by.iter().any(|f| wanted.features.contains(f)))
        .collect();
    let kept_names = |folder: &Path| -> BTreeSet<String> {
        keep.iter()
            .filter(|a| dir.download_path(a).parent() == Some(folder))
            .flat_map(|a| {
                let mut names = vec![
                    a.file_name.to_string(),
                    format!("{}{PART_SUFFIX}", a.file_name),
                ];
                if let AssetKind::Zip { dir } = a.kind {
                    names.push(dir.to_string());
                }
                names
            })
            .collect()
    };
    for folder in [dir.bin(), dir.models()] {
        let names = kept_names(&folder);
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            if !names.contains(&*entry.file_name().to_string_lossy()) {
                remove(&entry.path(), &mut failed);
            }
        }
    }
    if !wanted.features.contains(&Feature::SemanticSearch) {
        remove(&dir.vectors(), &mut failed);
    }
    failed
}

/// Deletes a file or a folder, as much of it as possible.
fn remove(path: &Path, failed: &mut Vec<PathBuf>) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if !meta.is_dir() {
        if fs::remove_file(path).is_err() {
            failed.push(path.to_path_buf());
        }
        return;
    }
    if fs::remove_dir_all(path).is_ok() {
        return;
    }
    let before = failed.len();
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            remove(&entry.path(), failed);
        }
    }
    // A folder left non-empty is reported through its children.
    if fs::remove_dir(path).is_err() && failed.len() == before {
        failed.push(path.to_path_buf());
    }
}

/// Status of each option: ready, bytes to download, bytes it frees.
pub fn feature_status(dir: &AiDir, assets: &[Asset], wanted: &Wanted) -> Vec<FeatureStatus> {
    Feature::ALL
        .iter()
        .map(|&feature| {
            let mine: Vec<&Asset> = assets
                .iter()
                .filter(|a| a.needed_by.contains(&feature))
                .collect();
            if feature == Feature::Explanations && wanted.external_explanations {
                // Checked and served by the custom endpoint: nothing to fetch.
                return FeatureStatus {
                    feature,
                    wanted: true,
                    ready: true,
                    frees: 0,
                    to_download: 0,
                };
            }
            let is_wanted = wanted.features.contains(&feature);
            let others: Vec<Feature> = wanted
                .features
                .iter()
                .copied()
                .filter(|f| *f != feature)
                .collect();
            let mut frees: u64 = mine
                .iter()
                .filter(|a| !a.needed_by.iter().any(|f| others.contains(f)))
                .map(|a| {
                    disk_size(&dir.installed_path(a))
                        + disk_size(&download::part_path(&dir.download_path(a)))
                        + match a.kind {
                            AssetKind::Zip { .. } => disk_size(&dir.download_path(a)),
                            AssetKind::Model => 0,
                        }
                })
                .sum();
            if feature == Feature::SemanticSearch {
                frees += disk_size(&dir.vectors());
            }
            let to_download = mine
                .iter()
                .filter(|a| !dir.is_installed(a))
                .map(|a| a.size)
                .sum();
            FeatureStatus {
                feature,
                wanted: is_wanted,
                ready: is_wanted && mine.iter().all(|a| dir.is_installed(a)),
                frees: if is_wanted { frees } else { 0 },
                to_download,
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;

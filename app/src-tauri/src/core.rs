//! State shared by every window: settings, modules, remote execution.

use crate::errors;
use fennec_core::{Module, ModuleRegistry, ProjectProvider};
use fennec_settings::{Settings, Store, share};
use fennec_unreal::remote::RemoteExecution;
use fennec_unreal::{LaunchOptions, UnrealModule};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// Set once the Tauri app exists: AI install progress is broadcast to every
/// window through it.
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

pub fn set_app_handle(handle: AppHandle) {
    let _ = APP_HANDLE.set(handle);
}

/// Brings the window `label` to the front (a debug session stopped).
pub fn focus_window(label: &str) {
    if let Some(handle) = APP_HANDLE.get() {
        crate::commands::focus(handle, label);
    }
}

/// Event carrying a `fennec_ai::InstallStatus`, sent to every window.
pub const AI_INSTALL_EVENT: &str = "ai-install";

/// Delay before discovery is tried again after a failure.
const DISCOVERY_RETRY: Duration = Duration::from_secs(30);

pub struct AppCore {
    pub store: Store,
    pub settings: Mutex<Settings>,
    pub registry: Mutex<ModuleRegistry>,
    pub unreal_options: Arc<LaunchOptions>,
    remote: Mutex<Discovery>,
    /// Path a new window must open, by window label.
    pub pending_open: Mutex<HashMap<String, PathBuf>>,
    /// Files to show once the window's project is open, by window label:
    /// kept until the window takes them (`take_gotos`), so that none is lost
    /// while it loads.
    pub pending_goto: Mutex<HashMap<String, Vec<crate::cli::Goto>>>,
    /// Folder a window is opening, by window label, until it takes its first
    /// files: a second request for it goes there instead of a new window.
    pub opening: Mutex<HashMap<String, PathBuf>>,
    /// Downloads and clean-up of the `ai` module (shared by every window).
    pub ai: fennec_ai::Installer,
    /// The embedding `llama-server`, launched by the first request.
    pub ai_embeddings: fennec_ai::ModelServer,
    /// The explanation `llama-server`, launched by the first explanation
    /// (unused with a custom endpoint).
    pub ai_llm: fennec_ai::ModelServer,
    /// The explanation being generated: its id (chosen by the window) and
    /// its cancel. One answer at a time: a new request cancels it.
    pub explanation: Mutex<Option<(u64, fennec_ai::explain::CancelToken)>>,
}

impl AppCore {
    pub fn new(store: Store) -> Self {
        let settings = store.load_settings();
        let unreal = UnrealModule::default();
        let unreal_options = unreal.options.clone();
        #[allow(unused_mut)]
        let mut modules: Vec<Box<dyn Module>> = vec![
            Box::new(unreal),
            Box::new(fennec_dotnet::DotnetModule),
            Box::new(fennec_index::IndexModule),
            Box::new(fennec_ai::AiModule),
        ];
        // DbgEng is part of Windows (ADR-0012).
        #[cfg(windows)]
        modules.push(Box::new(fennec_debug::DebugModule));
        let mut registry = ModuleRegistry::new();
        for m in modules {
            registry.register(m);
        }
        registry.apply_saved(&settings.module_enabled(), &settings.module_values());
        let core = Self {
            store,
            settings: Mutex::new(settings),
            registry: Mutex::new(registry),
            unreal_options,
            remote: Mutex::new(Discovery::default()),
            pending_open: Mutex::new(HashMap::new()),
            pending_goto: Mutex::new(HashMap::new()),
            opening: Mutex::new(HashMap::new()),
            ai: new_ai_installer(),
            ai_embeddings: new_embedding_server(),
            ai_llm: new_llm_server(),
            explanation: Mutex::new(None),
        };
        // Key files left by a Fennec that did not exit cleanly.
        fennec_ai::clear_stale_keys(core.ai.dir());
        core.sync_ai_runtime();
        core.sync_unreal_options();
        // At startup only clean-up (an option unchecked while a file was in
        // use, an older pinned version): downloads wait for the user.
        core.sync_ai(false);
        core
    }

    pub fn providers(&self) -> Vec<Arc<dyn ProjectProvider>> {
        self.registry.lock().expect("registry").project_providers()
    }

    pub fn module_value(&self, module: &str, key: &str) -> Value {
        self.registry
            .lock()
            .expect("registry")
            .settings(module)
            .and_then(|s| s.get(key).cloned())
            .unwrap_or(Value::Null)
    }

    pub fn sync_unreal_options(&self) {
        let on = self.module_value(
            fennec_unreal::MODULE_ID,
            fennec_unreal::settings::REMOTE_EXECUTION,
        ) == Value::Bool(true);
        self.unreal_options
            .remote_execution
            .store(on, Ordering::Relaxed);
    }

    /// The `ai` module's settings, typed.
    pub fn ai_options(&self) -> fennec_ai::AiOptions {
        self.registry
            .lock()
            .expect("registry")
            .settings(fennec_ai::MODULE_ID)
            .map(fennec_ai::options_from)
            .unwrap_or_default()
    }

    /// What the `ai` module and its options ask for.
    pub fn ai_wanted(&self) -> fennec_ai::Wanted {
        let registry = self.registry.lock().expect("registry");
        let on = registry.is_enabled(fennec_ai::MODULE_ID);
        let options = registry
            .settings(fennec_ai::MODULE_ID)
            .map(fennec_ai::options_from)
            .unwrap_or_default();
        fennec_ai::Wanted::from_options(on, &options)
    }

    /// Applies the `ai` module state: deletes what is no longer needed and,
    /// with `download`, fetches what is missing (the user just checked an
    /// option, or asked to retry).
    pub fn sync_ai(&self, download: bool) {
        self.ai.sync(self.ai_wanted(), download);
    }

    /// Applies the `ai` settings to the servers: the idle delay at once, the
    /// VRAM margin at the next launch; stops a server whose option is off.
    /// Its files are deleted once it has exited (`ServerEvent::Exited`).
    pub fn sync_ai_runtime(&self) {
        let options = self.ai_options();
        self.ai_embeddings
            .set_options(fennec_ai::ServerOptions::for_role(
                fennec_ai::Role::Embeddings,
                &options,
            ));
        self.ai_llm.set_options(fennec_ai::ServerOptions::for_role(
            fennec_ai::Role::Llm,
            &options,
        ));
        let wanted = self.ai_wanted();
        if !wanted
            .features
            .contains(&fennec_ai::Feature::SemanticSearch)
        {
            self.ai_embeddings.stop();
        }
        // Off, or served by a custom endpoint: no local LLM.
        if !wanted.features.contains(&fennec_ai::Feature::Explanations) {
            self.ai_llm.stop();
        }
    }

    /// What the embedding server is doing now (for a window opened after
    /// its last event).
    pub fn ai_runtime_state(&self) -> AiRuntimeEvent {
        AiRuntimeEvent {
            role: self.ai_embeddings.role(),
            state: self.ai_embeddings.state(),
        }
    }

    /// A build, a Play or a Run starts: stops the AI servers that are idle
    /// so the Unreal editor gets the GPU (setting `unload_on_build_and_play`).
    /// One that is answering is left to finish; the next request loads it
    /// again. Silent: no status change beyond the server's own `Stopped`.
    pub fn unload_ai_for_gpu(&self) {
        if !self.ai_options().unload_on_build_and_play {
            return;
        }
        self.ai_embeddings.stop_if_idle();
        self.ai_llm.stop_if_idle();
    }

    /// Stops every AI server (no project open any more, or the user asked).
    pub fn stop_ai_servers(&self) {
        self.ai_embeddings.stop();
        self.ai_llm.stop();
    }

    /// Starts editor discovery on first use. `None` if the port is unavailable;
    /// after a failure, discovery is tried again at most every 30 s.
    pub fn remote(&self) -> Option<Arc<RemoteExecution>> {
        self.remote
            .lock()
            .expect("remote")
            .get(Instant::now(), RemoteExecution::start)
    }

    /// Why discovery is unavailable, while it is.
    pub fn discovery_error(&self) -> Option<String> {
        self.remote.lock().expect("remote").error.clone()
    }

    /// Writes module state back into `settings.toml`.
    pub fn persist_modules(&self) {
        let registry = self.registry.lock().expect("registry");
        let mut settings = self.settings.lock().expect("settings");
        for (manifest, enabled, _) in registry.manifests() {
            let mut section = registry.settings(manifest.id).cloned().unwrap_or_default();
            section.insert("enabled".into(), Value::Bool(enabled));
            settings.modules.insert(manifest.id.to_string(), section);
        }
        if let Err(e) = self.store.save_settings(&settings) {
            log::error!("cannot save settings: {e}");
        }
    }

    /// The text of "Export settings".
    pub fn export_settings(&self) -> Result<String, String> {
        let s = self.settings.lock().expect("settings");
        share::export(&s, MACHINE_ONLY).map_err(|e| e.to_string())
    }

    /// The current settings, and those they become with the shared file
    /// `path` imported (nothing is applied).
    pub fn read_import(&self, path: &Path) -> Result<(Settings, Settings), String> {
        let refuse = |e: &dyn std::fmt::Display| errors::with(errors::SETTINGS_FILE, e);
        let text = std::fs::read_to_string(path).map_err(|e| refuse(&e))?;
        let old = self.settings.lock().expect("settings").clone();
        let new = share::import(&old, &text, MACHINE_ONLY).map_err(|e| refuse(&e))?;
        Ok((old, new))
    }

    /// Replaces the settings and the modules' state with imported ones.
    /// Returns where the previous `settings.toml` was copied.
    pub fn apply_import(&self, new: Settings) -> Result<Option<PathBuf>, String> {
        let backup = self.store.backup_settings().map_err(|e| e.to_string())?;
        self.store.save_settings(&new).map_err(|e| e.to_string())?;
        {
            let mut registry = self.registry.lock().expect("registry");
            let mut enabled = new.module_enabled();
            keep_dependencies(&registry, &mut enabled);
            registry.apply_saved(&enabled, &new.module_values());
        }
        *self.settings.lock().expect("settings") = new;
        self.persist_modules();
        self.sync_unreal_options();
        Ok(backup)
    }

    pub fn save_settings(&self, new: Settings) -> Result<(), String> {
        let mut s = self.settings.lock().expect("settings");
        let modules = std::mem::take(&mut s.modules);
        *s = Settings { modules, ..new };
        self.store.save_settings(&s).map_err(|e| e.to_string())
    }
}

/// Module settings that "Export settings" leaves out and an import never
/// changes. The `ai` module: its options download or delete gigabytes, and
/// depend on the GPU. The others: paths and engines of this machine.
const MACHINE_ONLY: share::MachineOnly = share::MachineOnly {
    modules: &[fennec_ai::MODULE_ID],
    keys: &[
        (
            fennec_debug::MODULE_ID,
            fennec_debug::settings::EXTRA_NATVIS,
        ),
        (
            fennec_debug::MODULE_ID,
            fennec_debug::settings::SYMBOLS_NOTICE_OFF,
        ),
    ],
};

/// A module an import leaves on keeps the modules it needs: `index` off in
/// the file would otherwise turn `ai` off, and delete its models.
fn keep_dependencies(registry: &ModuleRegistry, enabled: &mut BTreeMap<String, bool>) {
    for (manifest, on, _) in registry.manifests() {
        if on && MACHINE_ONLY.modules.contains(&manifest.id) {
            for dependency in manifest.dependencies {
                enabled.insert((*dependency).into(), true);
            }
        }
    }
}

fn new_ai_installer() -> fennec_ai::Installer {
    let dir = fennec_ai::AiDir::system()
        .unwrap_or_else(|| fennec_ai::AiDir::new(std::env::temp_dir().join("Fennec").join("ai")));
    fennec_ai::Installer::new(dir, fennec_ai::ASSETS, |status| {
        if let Some(handle) = APP_HANDLE.get() {
            let _ = handle.emit(AI_INSTALL_EVENT, status);
        }
    })
}

/// Event carrying the state of an AI server (`fennec_ai::ServerState` plus
/// its `role`), sent to every window.
pub const AI_RUNTIME_EVENT: &str = "ai-runtime";

#[derive(serde::Serialize, Clone)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct AiRuntimeEvent {
    role: fennec_ai::Role,
    #[serde(flatten)]
    state: fennec_ai::ServerState,
}

fn ai_dir() -> fennec_ai::AiDir {
    fennec_ai::AiDir::system()
        .unwrap_or_else(|| fennec_ai::AiDir::new(std::env::temp_dir().join("Fennec").join("ai")))
}

fn new_embedding_server() -> fennec_ai::ModelServer {
    fennec_ai::ModelServer::embeddings(ai_dir(), fennec_ai::ServerOptions::default(), on_ai_event)
}

fn new_llm_server() -> fennec_ai::ModelServer {
    fennec_ai::ModelServer::llm(ai_dir(), fennec_ai::ServerOptions::default(), on_ai_event)
}

fn on_ai_event(event: fennec_ai::ServerEvent) {
    match event {
        fennec_ai::ServerEvent::Log(role, line) => {
            log::info!(target: "llama-server", "[{}] {line}", role.name())
        }
        fennec_ai::ServerEvent::State(role, state) => {
            if let Some(handle) = APP_HANDLE.get() {
                let _ = handle.emit(AI_RUNTIME_EVENT, AiRuntimeEvent { role, state });
            }
        }
        // Files it held (an option unchecked meanwhile) can go now.
        fennec_ai::ServerEvent::Exited(_) => {
            if let Some(handle) = APP_HANDLE.get() {
                use tauri::Manager;
                handle.state::<Arc<AppCore>>().sync_ai(false);
            }
        }
    }
}

/// Editor discovery, started lazily, with a back-off after a failure.
struct Discovery<T = RemoteExecution> {
    remote: Option<Arc<T>>,
    failed_at: Option<Instant>,
    error: Option<String>,
}

impl<T> Default for Discovery<T> {
    fn default() -> Self {
        Self {
            remote: None,
            failed_at: None,
            error: None,
        }
    }
}

impl<T> Discovery<T> {
    fn get<E: std::fmt::Display>(
        &mut self,
        now: Instant,
        start: impl FnOnce() -> Result<T, E>,
    ) -> Option<Arc<T>> {
        let due = self.failed_at.is_none_or(|t| now >= t + DISCOVERY_RETRY);
        if self.remote.is_none() && due {
            match start() {
                Ok(x) => {
                    self.remote = Some(Arc::new(x));
                    self.failed_at = None;
                    self.error = None;
                }
                Err(e) => {
                    let e = e.to_string();
                    // Log once per distinct error, not at every retry.
                    if self.error.as_deref() != Some(e.as_str()) {
                        log::warn!("remote execution discovery unavailable: {e}");
                    }
                    self.failed_at = Some(now);
                    self.error = Some(e);
                }
            }
        }
        self.remote.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_never_turns_ai_off() {
        let mut registry = ModuleRegistry::new();
        registry.register(Box::new(fennec_index::IndexModule));
        registry.register(Box::new(fennec_ai::AiModule));
        let file = || BTreeMap::from([(fennec_index::MODULE_ID.to_string(), false)]);
        // `ai` off here: the file decides.
        let mut enabled = file();
        keep_dependencies(&registry, &mut enabled);
        assert_eq!(enabled, file());

        registry.set_enabled(fennec_index::MODULE_ID, true).unwrap();
        registry.set_enabled(fennec_ai::MODULE_ID, true).unwrap();
        keep_dependencies(&registry, &mut enabled);
        registry.apply_saved(&enabled, &BTreeMap::new());
        assert!(registry.is_enabled(fennec_ai::MODULE_ID));
    }

    #[test]
    fn discovery_backs_off_after_a_failure() {
        let mut d = Discovery::<u32>::default();
        let t0 = Instant::now();
        let mut calls = 0;
        let fail = |calls: &mut u32| -> Result<u32, String> {
            *calls += 1;
            Err("port 6766 in use".into())
        };
        assert!(d.get(t0, || fail(&mut calls)).is_none());
        assert_eq!(d.error.as_deref(), Some("port 6766 in use"));
        // Within the back-off: no new attempt.
        assert!(
            d.get(t0 + Duration::from_secs(2), || fail(&mut calls))
                .is_none()
        );
        assert!(
            d.get(t0 + Duration::from_secs(29), || fail(&mut calls))
                .is_none()
        );
        assert_eq!(calls, 1);
        // After it: tried again, and success clears the error.
        let r = d.get(t0 + DISCOVERY_RETRY, || Ok::<_, String>(7));
        assert_eq!(r.as_deref(), Some(&7));
        assert!(d.error.is_none());
        // Started: never restarted.
        let r = d.get(t0 + DISCOVERY_RETRY * 3, || Ok::<_, String>(8));
        assert_eq!(r.as_deref(), Some(&7));
    }
}

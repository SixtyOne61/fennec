//! State shared by every window: settings, modules, remote execution.

use fennec_core::{Module, ModuleRegistry, ProjectProvider};
use fennec_settings::{Settings, Store};
use fennec_unreal::remote::RemoteExecution;
use fennec_unreal::{LaunchOptions, UnrealModule};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

pub struct AppCore {
    pub store: Store,
    pub settings: Mutex<Settings>,
    pub registry: Mutex<ModuleRegistry>,
    pub unreal_options: Arc<LaunchOptions>,
    remote: Mutex<Option<Arc<RemoteExecution>>>,
    /// Path a new window must open, by window label.
    pub pending_open: Mutex<HashMap<String, PathBuf>>,
}

impl AppCore {
    pub fn new(store: Store) -> Self {
        let settings = store.load_settings();
        let unreal = UnrealModule::default();
        let unreal_options = unreal.options.clone();
        let modules: Vec<Box<dyn Module>> =
            vec![Box::new(unreal), Box::new(fennec_dotnet::DotnetModule)];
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
            remote: Mutex::new(None),
            pending_open: Mutex::new(HashMap::new()),
        };
        core.sync_unreal_options();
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

    /// Starts editor discovery on first use. `None` if the port is unavailable.
    pub fn remote(&self) -> Option<Arc<RemoteExecution>> {
        let mut r = self.remote.lock().expect("remote");
        if r.is_none() {
            match RemoteExecution::start() {
                Ok(x) => *r = Some(Arc::new(x)),
                Err(e) => eprintln!("remote execution discovery unavailable: {e}"),
            }
        }
        r.clone()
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
            eprintln!("cannot save settings: {e}");
        }
    }

    pub fn save_settings(&self, new: Settings) -> Result<(), String> {
        let mut s = self.settings.lock().expect("settings");
        let modules = std::mem::take(&mut s.modules);
        *s = Settings { modules, ..new };
        self.store.save_settings(&s).map_err(|e| e.to_string())
    }
}

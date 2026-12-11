//! The `debug` module (ADR-0002, ADR-0012): its manifest and settings. Off
//! by default, registered on Windows only; its UI shows for Unreal projects
//! only in this phase.

use fennec_core::{Module, ModuleManifest, SettingField, SettingKind};
use serde_json::{Map, Value};
use std::path::PathBuf;

pub const MODULE_ID: &str = "debug";

/// Setting keys of the `debug` module.
pub mod settings {
    /// Stop at an Unreal `ensure`'s debug break; off: the session goes on by
    /// itself after it.
    pub const STOP_ON_ENSURE: &str = "stop_on_ensure";
    /// Add the Microsoft public symbol server to the symbol path (downloads
    /// PDB files of Windows DLLs into a local cache).
    pub const MS_SYMBOL_SERVER: &str = "ms_symbol_server";
    /// More `.natvis` files, separated by `;`.
    pub const EXTRA_NATVIS: &str = "extra_natvis";
    /// Hidden: the engine builds whose "no engine symbols" notice is not
    /// shown again, one per line (`EngineInstall::build_key`).
    pub const SYMBOLS_NOTICE_OFF: &str = "symbols_notice_off";
}

static MANIFEST: ModuleManifest = ModuleManifest {
    id: MODULE_ID,
    name: "modules.debug.name",
    description: "modules.debug.description",
    default_enabled: false,
    dependencies: &[],
};

pub struct DebugModule;

impl Module for DebugModule {
    fn manifest(&self) -> &ModuleManifest {
        &MANIFEST
    }

    fn settings_schema(&self) -> Vec<SettingField> {
        let defaults = DebugOptions::default();
        vec![
            SettingField {
                key: settings::STOP_ON_ENSURE,
                hidden: false,
                kind: SettingKind::Bool {
                    default: defaults.stop_on_ensure,
                },
            },
            SettingField {
                key: settings::MS_SYMBOL_SERVER,
                hidden: false,
                kind: SettingKind::Bool {
                    default: defaults.ms_symbol_server,
                },
            },
            SettingField {
                key: settings::EXTRA_NATVIS,
                hidden: false,
                kind: SettingKind::Text {
                    default: String::new(),
                },
            },
            SettingField {
                key: settings::SYMBOLS_NOTICE_OFF,
                hidden: true,
                kind: SettingKind::Text {
                    default: String::new(),
                },
            },
        ]
    }
}

/// The module's settings, typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugOptions {
    pub stop_on_ensure: bool,
    pub ms_symbol_server: bool,
    pub extra_natvis: Vec<PathBuf>,
}

impl Default for DebugOptions {
    fn default() -> Self {
        Self {
            stop_on_ensure: true,
            ms_symbol_server: false,
            extra_natvis: Vec::new(),
        }
    }
}

/// Options from the module's saved values (already sanitized by the
/// registry; anything missing takes its default).
pub fn options_from(values: &Map<String, Value>) -> DebugOptions {
    let d = DebugOptions::default();
    let flag =
        |key: &str, default: bool| values.get(key).and_then(Value::as_bool).unwrap_or(default);
    DebugOptions {
        stop_on_ensure: flag(settings::STOP_ON_ENSURE, d.stop_on_ensure),
        ms_symbol_server: flag(settings::MS_SYMBOL_SERVER, d.ms_symbol_server),
        extra_natvis: values
            .get(settings::EXTRA_NATVIS)
            .and_then(Value::as_str)
            .map(natvis_list)
            .unwrap_or_default(),
    }
}

/// `a.natvis; "C:\b c\d.natvis"` → the paths, trimmed of spaces and
/// quotes, empty entries dropped.
pub fn natvis_list(text: &str) -> Vec<PathBuf> {
    text.split(';')
        .map(|p| p.trim().trim_matches('"').trim())
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Whether the "no engine symbols" notice is off for the engine build
/// `key`, in the saved list `off` (one key per line).
pub fn symbols_notice_off(off: &str, key: &str) -> bool {
    off.lines().any(|l| l == key)
}

/// The saved list `off` with `key` added (once).
pub fn with_symbols_notice_off(off: &str, key: &str) -> String {
    if symbols_notice_off(off, key) {
        return off.to_string();
    }
    off.lines()
        .filter(|l| !l.is_empty())
        .chain(std::iter::once(key))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use fennec_core::ModuleRegistry;
    use serde_json::json;

    #[test]
    fn off_by_default_with_its_settings() {
        let mut r = ModuleRegistry::new();
        r.register(Box::new(DebugModule));
        assert!(!r.is_enabled(MODULE_ID));
        let options = options_from(r.settings(MODULE_ID).unwrap());
        assert_eq!(options, DebugOptions::default());
        assert!(options.stop_on_ensure);
        assert!(!options.ms_symbol_server);
        assert!(options.extra_natvis.is_empty());
    }

    #[test]
    fn the_symbols_notice_is_turned_off_per_engine_build() {
        let a = r"C:\UE_5.5@5.5.4";
        let b = r"D:\Powerz@5.7.4";
        assert!(!symbols_notice_off("", a));
        let off = with_symbols_notice_off("", a);
        assert!(symbols_notice_off(&off, a));
        assert!(!symbols_notice_off(&off, b));
        let off = with_symbols_notice_off(&off, b);
        assert_eq!(with_symbols_notice_off(&off, a), off);
        assert!(symbols_notice_off(&off, a) && symbols_notice_off(&off, b));
        // Another version of the same folder is another build.
        assert!(!symbols_notice_off(&off, r"C:\UE_5.5@5.5.5"));
    }

    #[test]
    fn saved_values_are_typed() {
        let values = json!({
            "stop_on_ensure": false,
            "ms_symbol_server": true,
            "extra_natvis": r#" C:\a.natvis ; "D:\My Types\b.natvis";; "#,
        });
        let options = options_from(values.as_object().unwrap());
        assert!(!options.stop_on_ensure);
        assert!(options.ms_symbol_server);
        assert_eq!(
            options.extra_natvis,
            [
                PathBuf::from(r"C:\a.natvis"),
                PathBuf::from(r"D:\My Types\b.natvis")
            ]
        );
    }
}

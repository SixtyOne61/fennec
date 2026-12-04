//! The `index` module (ADR-0002): its manifest and settings. Disabled, the
//! app opens no database and starts no thread.

use crate::IndexOptions;
use fennec_core::{Module, ModuleManifest, SettingField, SettingKind};
use serde_json::{Map, Value};

pub const MODULE_ID: &str = "index";

/// Setting keys of the `index` module.
pub mod settings {
    /// Parsing threads, 1 to 8 (default 2).
    pub const THREADS: &str = "threads";
    /// Extra macros to mask before parsing, separated by commas or spaces.
    pub const EXTRA_MACROS: &str = "extra_macros";
    /// Index the public headers of the engine too (Unreal projects).
    pub const ENGINE_HEADERS: &str = "engine_headers";
}

static MANIFEST: ModuleManifest = ModuleManifest {
    id: MODULE_ID,
    name: "modules.index.name",
    description: "modules.index.description",
    default_enabled: true,
    dependencies: &[],
};

pub struct IndexModule;

impl Module for IndexModule {
    fn manifest(&self) -> &ModuleManifest {
        &MANIFEST
    }

    fn settings_schema(&self) -> Vec<SettingField> {
        vec![
            SettingField {
                key: settings::THREADS,
                hidden: false,
                kind: SettingKind::Int {
                    default: 2,
                    min: 1,
                    max: 8,
                },
            },
            SettingField {
                key: settings::EXTRA_MACROS,
                hidden: false,
                kind: SettingKind::Text {
                    default: String::new(),
                },
            },
            SettingField {
                key: settings::ENGINE_HEADERS,
                hidden: false,
                kind: SettingKind::Bool { default: false },
            },
        ]
    }
}

/// Macro names from the `extra_macros` setting: identifiers separated by
/// commas, spaces or semicolons.
pub fn parse_macros(text: &str) -> Vec<String> {
    text.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .map(str::trim)
        .filter(|m| !m.is_empty() && m.chars().all(|c| c.is_alphanumeric() || c == '_'))
        .map(String::from)
        .collect()
}

/// Whether the engine headers are wanted (the `engine_headers` setting).
pub fn engine_headers_wanted(values: &Map<String, Value>) -> bool {
    values
        .get(settings::ENGINE_HEADERS)
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Indexer options from the module's saved values.
pub fn options_from(values: &Map<String, Value>) -> IndexOptions {
    let defaults = IndexOptions::default();
    IndexOptions {
        threads: values
            .get(settings::THREADS)
            .and_then(Value::as_u64)
            .map_or(defaults.threads, |t| t.clamp(1, 8) as usize),
        extra_macros: values
            .get(settings::EXTRA_MACROS)
            .and_then(Value::as_str)
            .map(parse_macros)
            .unwrap_or_default(),
        code_roots: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn macros_are_split_on_commas_spaces_and_semicolons() {
        assert_eq!(
            parse_macros("MYGAME_EXPORT, CUSTOM_BODY;  OTHER\nLAST"),
            ["MYGAME_EXPORT", "CUSTOM_BODY", "OTHER", "LAST"]
        );
        assert_eq!(parse_macros("  ,; "), Vec::<String>::new());
        // Not identifiers: dropped rather than masked blindly.
        assert_eq!(parse_macros("OK, not-ok, FOO(x)"), ["OK"]);
    }

    #[test]
    fn options_come_from_the_saved_values() {
        let values = json!({ "threads": 4, "extra_macros": "A, B" });
        let o = options_from(values.as_object().unwrap());
        assert_eq!(o.threads, 4);
        assert_eq!(o.extra_macros, ["A", "B"]);
        assert_eq!(options_from(&Map::new()), IndexOptions::default());
    }

    #[test]
    fn the_module_is_on_by_default_and_has_no_dependency() {
        let m = IndexModule;
        assert!(m.manifest().default_enabled);
        assert!(m.manifest().dependencies.is_empty());
        let keys: Vec<_> = m.settings_schema().iter().map(|f| f.key).collect();
        assert_eq!(keys, ["threads", "extra_macros", "engine_headers"]);
    }

    #[test]
    fn the_engine_headers_are_off_unless_asked_for() {
        assert!(!engine_headers_wanted(&Map::new()));
        let on = json!({ "engine_headers": true });
        assert!(engine_headers_wanted(on.as_object().unwrap()));
        let junk = json!({ "engine_headers": "yes" });
        assert!(!engine_headers_wanted(junk.as_object().unwrap()));
    }
}

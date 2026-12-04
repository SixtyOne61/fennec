//! The `ai` module (ADR-0002): its manifest and settings. Off by default and
//! dependent on `index`, whose symbols it embeds.

use fennec_core::{Module, ModuleManifest, SettingField, SettingKind};
use serde_json::{Map, Value};

pub const MODULE_ID: &str = "ai";

/// Setting keys of the `ai` module.
pub mod settings {
    /// Semantic search (3a): checking it downloads the embedding model.
    pub const SEMANTIC_SEARCH: &str = "semantic_search";
    /// Explanations (3b): checking it downloads the LLM.
    pub const EXPLANATIONS: &str = "explanations";
    /// An OpenAI-compatible server on this machine (Ollama, LM Studio) used
    /// for explanations instead of the pinned LLM; empty = the pinned LLM.
    pub const CUSTOM_ENDPOINT: &str = "custom_endpoint";
    /// The model name sent to the custom endpoint (Ollama needs one).
    pub const CUSTOM_ENDPOINT_MODEL: &str = "custom_endpoint_model";
    /// Minutes without a request before a model is unloaded; 0 = never.
    pub const IDLE_UNLOAD_MINUTES: &str = "idle_unload_minutes";
    /// Minutes without a request before the explanation LLM is unloaded
    /// (its own delay: it holds about 4 GB of VRAM); 0 = never.
    pub const LLM_IDLE_UNLOAD_MINUTES: &str = "llm_idle_unload_minutes";
    /// Stop idle models when a build, a Play or a Run starts, so the Unreal
    /// editor gets the GPU.
    pub const UNLOAD_ON_BUILD_AND_PLAY: &str = "unload_on_build_and_play";
    /// VRAM left free for other programs (the Unreal editor) when a model
    /// is placed on the GPU, in MB.
    pub const VRAM_MARGIN_MB: &str = "vram_margin_mb";
}

static MANIFEST: ModuleManifest = ModuleManifest {
    id: MODULE_ID,
    name: "modules.ai.name",
    description: "modules.ai.description",
    default_enabled: false,
    dependencies: &[fennec_index::MODULE_ID],
};

pub struct AiModule;

impl Module for AiModule {
    fn manifest(&self) -> &ModuleManifest {
        &MANIFEST
    }

    fn settings_schema(&self) -> Vec<SettingField> {
        let defaults = AiOptions::default();
        vec![
            SettingField {
                key: settings::SEMANTIC_SEARCH,
                hidden: false,
                kind: SettingKind::Bool {
                    default: defaults.semantic_search,
                },
            },
            SettingField {
                key: settings::EXPLANATIONS,
                hidden: false,
                kind: SettingKind::Bool {
                    default: defaults.explanations,
                },
            },
            SettingField {
                key: settings::CUSTOM_ENDPOINT,
                hidden: false,
                kind: SettingKind::Text {
                    default: String::new(),
                },
            },
            SettingField {
                key: settings::CUSTOM_ENDPOINT_MODEL,
                hidden: false,
                kind: SettingKind::Text {
                    default: String::new(),
                },
            },
            SettingField {
                key: settings::IDLE_UNLOAD_MINUTES,
                hidden: false,
                kind: SettingKind::Int {
                    default: i64::from(defaults.idle_unload_minutes),
                    min: 0,
                    max: 1440,
                },
            },
            SettingField {
                key: settings::LLM_IDLE_UNLOAD_MINUTES,
                hidden: false,
                kind: SettingKind::Int {
                    default: i64::from(defaults.llm_idle_unload_minutes),
                    min: 0,
                    max: 1440,
                },
            },
            SettingField {
                key: settings::UNLOAD_ON_BUILD_AND_PLAY,
                hidden: false,
                kind: SettingKind::Bool {
                    default: defaults.unload_on_build_and_play,
                },
            },
            SettingField {
                key: settings::VRAM_MARGIN_MB,
                hidden: false,
                kind: SettingKind::Int {
                    default: i64::from(defaults.vram_margin_mb),
                    min: 0,
                    max: 32768,
                },
            },
        ]
    }
}

/// The module's settings, typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiOptions {
    pub semantic_search: bool,
    pub explanations: bool,
    /// As typed; see [`crate::explain::CustomEndpoint::parse`].
    pub custom_endpoint: String,
    pub custom_endpoint_model: String,
    /// Idle delay of the embedding model.
    pub idle_unload_minutes: u32,
    /// Idle delay of the explanation LLM.
    pub llm_idle_unload_minutes: u32,
    pub unload_on_build_and_play: bool,
    pub vram_margin_mb: u32,
}

impl Default for AiOptions {
    /// Semantic search is on as soon as the module is: enabling the module
    /// is the one click that gets it started (the checkbox is the consent).
    fn default() -> Self {
        Self {
            semantic_search: true,
            explanations: false,
            custom_endpoint: String::new(),
            custom_endpoint_model: String::new(),
            idle_unload_minutes: 5,
            llm_idle_unload_minutes: 2,
            unload_on_build_and_play: true,
            vram_margin_mb: 1536,
        }
    }
}

/// Options from the module's saved values (already sanitized by the
/// registry; missing or invalid values fall back to the defaults).
pub fn options_from(values: &Map<String, Value>) -> AiOptions {
    let d = AiOptions::default();
    let flag = |key, default| values.get(key).and_then(Value::as_bool).unwrap_or(default);
    let text = |key: &str| {
        values
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let int = |key, default: u32| {
        values
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(default)
    };
    AiOptions {
        semantic_search: flag(settings::SEMANTIC_SEARCH, d.semantic_search),
        explanations: flag(settings::EXPLANATIONS, d.explanations),
        custom_endpoint: text(settings::CUSTOM_ENDPOINT),
        custom_endpoint_model: text(settings::CUSTOM_ENDPOINT_MODEL),
        idle_unload_minutes: int(settings::IDLE_UNLOAD_MINUTES, d.idle_unload_minutes),
        llm_idle_unload_minutes: int(settings::LLM_IDLE_UNLOAD_MINUTES, d.llm_idle_unload_minutes),
        unload_on_build_and_play: flag(
            settings::UNLOAD_ON_BUILD_AND_PLAY,
            d.unload_on_build_and_play,
        ),
        vram_margin_mb: int(settings::VRAM_MARGIN_MB, d.vram_margin_mb),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fennec_core::{ModuleError, ModuleRegistry};
    use fennec_index::IndexModule;
    use serde_json::json;
    use std::collections::BTreeMap;

    fn registry() -> ModuleRegistry {
        let mut r = ModuleRegistry::new();
        r.register(Box::new(IndexModule));
        r.register(Box::new(AiModule));
        r
    }

    #[test]
    fn the_module_is_off_by_default_and_needs_the_index() {
        let m = AiModule;
        assert!(!m.manifest().default_enabled);
        assert_eq!(m.manifest().dependencies, ["index"]);
        let r = registry();
        assert!(r.is_enabled("index"));
        assert!(!r.is_enabled("ai"));
    }

    #[test]
    fn it_cannot_be_enabled_without_the_index() {
        let mut r = registry();
        r.set_enabled("index", false).unwrap();
        assert_eq!(
            r.set_enabled("ai", true),
            Err(ModuleError::MissingDependency {
                module: "ai".into(),
                dependency: "index".into()
            })
        );
        r.set_enabled("index", true).unwrap();
        r.set_enabled("ai", true).unwrap();
        // While `ai` is on, the index stays: turning it off is refused
        // rather than silently turning `ai` off (which deletes its models).
        assert_eq!(
            r.set_enabled("index", false),
            Err(ModuleError::Required("index".into(), "ai".into()))
        );
    }

    #[test]
    fn a_saved_state_with_the_index_off_turns_ai_off() {
        let mut r = registry();
        let enabled = BTreeMap::from([("index".to_string(), false), ("ai".to_string(), true)]);
        r.apply_saved(&enabled, &BTreeMap::new());
        assert!(!r.is_enabled("ai"));
    }

    #[test]
    fn settings_have_defaults_and_are_validated() {
        let mut r = registry();
        assert_eq!(
            options_from(r.settings("ai").unwrap()),
            AiOptions::default()
        );
        assert_eq!(
            AiOptions::default(),
            AiOptions {
                semantic_search: true,
                explanations: false,
                custom_endpoint: String::new(),
                custom_endpoint_model: String::new(),
                idle_unload_minutes: 5,
                llm_idle_unload_minutes: 2,
                unload_on_build_and_play: true,
                vram_margin_mb: 1536
            }
        );
        // Out of range or wrong type: back to the default.
        assert_eq!(
            r.set_setting("ai", "idle_unload_minutes", json!(-1))
                .unwrap(),
            json!(5)
        );
        assert_eq!(
            r.set_setting("ai", "llm_idle_unload_minutes", json!(5000))
                .unwrap(),
            json!(2)
        );
        assert_eq!(
            r.set_setting("ai", "unload_on_build_and_play", json!(1))
                .unwrap(),
            json!(true)
        );
        assert_eq!(
            r.set_setting("ai", "vram_margin_mb", json!(99999)).unwrap(),
            json!(1536)
        );
        assert_eq!(
            r.set_setting("ai", "semantic_search", json!("yes"))
                .unwrap(),
            json!(true)
        );
        // Valid values are kept; 0 means "never unload".
        assert_eq!(
            r.set_setting("ai", "idle_unload_minutes", json!(0))
                .unwrap(),
            json!(0)
        );
        assert_eq!(
            r.set_setting("ai", "explanations", json!(true)).unwrap(),
            json!(true)
        );
        let o = options_from(r.settings("ai").unwrap());
        assert_eq!(o.idle_unload_minutes, 0);
        assert!(o.explanations);
        // The LLM keeps its own delay; the toggle is read back.
        r.set_setting("ai", "llm_idle_unload_minutes", json!(0))
            .unwrap();
        r.set_setting("ai", "unload_on_build_and_play", json!(false))
            .unwrap();
        let o = options_from(r.settings("ai").unwrap());
        assert_eq!(o.llm_idle_unload_minutes, 0);
        assert_eq!(o.idle_unload_minutes, 0);
        assert!(!o.unload_on_build_and_play);
    }

    #[test]
    fn every_setting_is_shown_and_the_endpoint_is_trimmed_text() {
        let schema = AiModule.settings_schema();
        let shown: Vec<_> = schema.iter().filter(|f| !f.hidden).map(|f| f.key).collect();
        assert_eq!(
            shown,
            [
                "semantic_search",
                "explanations",
                "custom_endpoint",
                "custom_endpoint_model",
                "idle_unload_minutes",
                "llm_idle_unload_minutes",
                "unload_on_build_and_play",
                "vram_margin_mb"
            ]
        );
        let mut r = registry();
        r.set_setting("ai", "custom_endpoint", json!("  http://localhost:11434  "))
            .unwrap();
        r.set_setting("ai", "custom_endpoint_model", json!("qwen3:4b"))
            .unwrap();
        let o = options_from(r.settings("ai").unwrap());
        assert_eq!(o.custom_endpoint, "http://localhost:11434");
        assert_eq!(o.custom_endpoint_model, "qwen3:4b");
    }
}

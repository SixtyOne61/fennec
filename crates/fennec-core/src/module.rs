//! Feature modules (ADR-0002): each can be switched on and off and exposes its
//! settings as a schema the UI renders.

use crate::ProjectProvider;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ModuleManifest {
    pub id: &'static str,
    /// i18n key prefix for the name and description (`modules.<id>.name`).
    pub name: &'static str,
    pub description: &'static str,
    pub default_enabled: bool,
    pub dependencies: &'static [&'static str],
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SettingKind {
    Bool {
        default: bool,
    },
    Int {
        default: i64,
        min: i64,
        max: i64,
    },
    Text {
        default: String,
    },
    Choice {
        default: String,
        options: Vec<String>,
    },
}

/// One field of a module's settings form.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SettingField {
    pub key: &'static str,
    pub kind: SettingKind,
    /// Kept and validated but not shown in the settings form (an option
    /// whose feature is not shipped yet).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts", ts(as = "Option<bool>", optional))]
    pub hidden: bool,
}

impl SettingField {
    fn default_value(&self) -> Value {
        match &self.kind {
            SettingKind::Bool { default } => Value::Bool(*default),
            SettingKind::Int { default, .. } => Value::from(*default),
            SettingKind::Text { default } | SettingKind::Choice { default, .. } => {
                Value::String(default.clone())
            }
        }
    }

    /// Returns `value` if it fits the field, otherwise the default.
    fn sanitize(&self, value: Option<&Value>) -> Value {
        let ok = match (&self.kind, value) {
            (SettingKind::Bool { .. }, Some(Value::Bool(_))) => true,
            (SettingKind::Int { min, max, .. }, Some(Value::Number(n))) => {
                n.as_i64().is_some_and(|v| (*min..=*max).contains(&v))
            }
            (SettingKind::Text { .. }, Some(Value::String(_))) => true,
            (SettingKind::Choice { options, .. }, Some(Value::String(s))) => options.contains(s),
            _ => false,
        };
        if ok {
            value.cloned().unwrap_or(Value::Null)
        } else {
            self.default_value()
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ModuleError {
    #[error("unknown module `{0}`")]
    Unknown(String),
    #[error("module `{module}` needs `{dependency}`, which is disabled or missing")]
    MissingDependency { module: String, dependency: String },
    #[error("module `{0}` is needed by `{1}`")]
    Required(String, String),
}

/// A feature module. A disabled module must hold no resources.
pub trait Module: Send + Sync {
    fn manifest(&self) -> &ModuleManifest;

    fn settings_schema(&self) -> Vec<SettingField> {
        Vec::new()
    }

    /// Project types this module adds.
    fn project_providers(&self) -> Vec<Arc<dyn ProjectProvider>> {
        Vec::new()
    }
}

struct Entry {
    module: Box<dyn Module>,
    enabled: bool,
    settings: Map<String, Value>,
}

/// All compiled-in modules and their enabled state and settings.
#[derive(Default)]
pub struct ModuleRegistry {
    entries: BTreeMap<&'static str, Entry>,
}

impl ModuleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, module: Box<dyn Module>) {
        let id = module.manifest().id;
        let enabled = module.manifest().default_enabled;
        let mut entry = Entry {
            module,
            enabled,
            settings: Map::new(),
        };
        entry.settings = sanitized(&entry, &Map::new());
        self.entries.insert(id, entry);
    }

    /// Applies saved state. Unknown ids are ignored; invalid values fall back
    /// to defaults; modules with a disabled dependency end up disabled.
    pub fn apply_saved(
        &mut self,
        enabled: &BTreeMap<String, bool>,
        settings: &BTreeMap<String, Map<String, Value>>,
    ) {
        for (id, entry) in self.entries.iter_mut() {
            if let Some(&on) = enabled.get(*id) {
                entry.enabled = on;
            }
            let saved = settings.get(*id).cloned().unwrap_or_default();
            entry.settings = sanitized(entry, &saved);
        }
        // Disable anything whose dependency is off, until stable.
        loop {
            let off: Vec<&'static str> = self
                .entries
                .iter()
                .filter(|(_, e)| e.enabled)
                .filter(|(_, e)| {
                    e.module
                        .manifest()
                        .dependencies
                        .iter()
                        .any(|d| !self.is_enabled(d))
                })
                .map(|(id, _)| *id)
                .collect();
            if off.is_empty() {
                break;
            }
            for id in off {
                self.entries.get_mut(id).expect("present").enabled = false;
            }
        }
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.entries.get(id).is_some_and(|e| e.enabled)
    }

    /// Enables or disables a module, checking dependencies in both directions.
    pub fn set_enabled(&mut self, id: &str, on: bool) -> Result<(), ModuleError> {
        let entry = self
            .entries
            .get(id)
            .ok_or_else(|| ModuleError::Unknown(id.into()))?;
        if on {
            for dep in entry.module.manifest().dependencies {
                if !self.is_enabled(dep) {
                    return Err(ModuleError::MissingDependency {
                        module: id.into(),
                        dependency: (*dep).into(),
                    });
                }
            }
        } else if let Some(user) = self
            .entries
            .values()
            .find(|e| e.enabled && e.module.manifest().dependencies.contains(&id))
        {
            return Err(ModuleError::Required(
                id.into(),
                user.module.manifest().id.into(),
            ));
        }
        self.entries.get_mut(id).expect("checked").enabled = on;
        Ok(())
    }

    pub fn settings(&self, id: &str) -> Option<&Map<String, Value>> {
        self.entries.get(id).map(|e| &e.settings)
    }

    /// Updates one setting; returns the stored (sanitized) value.
    pub fn set_setting(&mut self, id: &str, key: &str, value: Value) -> Result<Value, ModuleError> {
        let entry = self
            .entries
            .get_mut(id)
            .ok_or_else(|| ModuleError::Unknown(id.into()))?;
        let field = entry
            .module
            .settings_schema()
            .into_iter()
            .find(|f| f.key == key)
            .ok_or_else(|| ModuleError::Unknown(format!("{id}.{key}")))?;
        let v = field.sanitize(Some(&value));
        entry.settings.insert(key.into(), v.clone());
        Ok(v)
    }

    pub fn manifests(&self) -> Vec<(ModuleManifest, bool, Vec<SettingField>)> {
        self.entries
            .values()
            .map(|e| {
                (
                    e.module.manifest().clone(),
                    e.enabled,
                    e.module.settings_schema(),
                )
            })
            .collect()
    }

    /// Providers of enabled modules only.
    pub fn project_providers(&self) -> Vec<Arc<dyn ProjectProvider>> {
        self.entries
            .values()
            .filter(|e| e.enabled)
            .flat_map(|e| e.module.project_providers())
            .collect()
    }

    pub fn enabled_ids(&self) -> BTreeSet<&'static str> {
        self.entries
            .iter()
            .filter(|(_, e)| e.enabled)
            .map(|(id, _)| *id)
            .collect()
    }
}

fn sanitized(entry: &Entry, saved: &Map<String, Value>) -> Map<String, Value> {
    entry
        .module
        .settings_schema()
        .iter()
        .map(|f| (f.key.to_string(), f.sanitize(saved.get(f.key))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct M(ModuleManifest);
    impl Module for M {
        fn manifest(&self) -> &ModuleManifest {
            &self.0
        }
        fn settings_schema(&self) -> Vec<SettingField> {
            vec![
                SettingField {
                    key: "idle_secs",
                    hidden: false,
                    kind: SettingKind::Int {
                        default: 300,
                        min: 30,
                        max: 3600,
                    },
                },
                SettingField {
                    key: "mode",
                    hidden: false,
                    kind: SettingKind::Choice {
                        default: "a".into(),
                        options: vec!["a".into(), "b".into()],
                    },
                },
            ]
        }
    }

    fn module(id: &'static str, on: bool, deps: &'static [&'static str]) -> Box<dyn Module> {
        Box::new(M(ModuleManifest {
            id,
            name: id,
            description: "",
            default_enabled: on,
            dependencies: deps,
        }))
    }

    fn registry() -> ModuleRegistry {
        let mut r = ModuleRegistry::new();
        r.register(module("index", true, &[]));
        r.register(module("ai", false, &["index"]));
        r
    }

    #[test]
    fn defaults_and_dependency_checks() {
        let mut r = registry();
        assert!(r.is_enabled("index"));
        assert!(!r.is_enabled("ai"));
        r.set_enabled("ai", true).unwrap();
        assert_eq!(
            r.set_enabled("index", false),
            Err(ModuleError::Required("index".into(), "ai".into()))
        );
        r.set_enabled("ai", false).unwrap();
        r.set_enabled("index", false).unwrap();
        assert!(matches!(
            r.set_enabled("ai", true),
            Err(ModuleError::MissingDependency { .. })
        ));
    }

    #[test]
    fn saved_state_disables_orphans_and_sanitizes_settings() {
        let mut r = registry();
        let enabled = BTreeMap::from([("index".to_string(), false), ("ai".to_string(), true)]);
        let mut ai = Map::new();
        ai.insert("idle_secs".into(), Value::from(5)); // below min
        ai.insert("mode".into(), Value::from("b"));
        let settings = BTreeMap::from([("ai".to_string(), ai)]);
        r.apply_saved(&enabled, &settings);
        assert!(!r.is_enabled("ai"), "ai depends on disabled index");
        let s = r.settings("ai").unwrap();
        assert_eq!(s["idle_secs"], Value::from(300));
        assert_eq!(s["mode"], Value::from("b"));
    }

    #[test]
    fn set_setting_validates() {
        let mut r = registry();
        assert_eq!(
            r.set_setting("ai", "mode", Value::from("zzz")).unwrap(),
            Value::from("a")
        );
        assert_eq!(
            r.set_setting("ai", "idle_secs", Value::from(60)).unwrap(),
            Value::from(60)
        );
        assert!(r.set_setting("ai", "nope", Value::Null).is_err());
    }
}

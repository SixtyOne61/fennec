//! The `unreal` module: Unreal Engine projects.

pub mod clean;
pub mod config;
pub mod editor_process;
pub mod engine;
pub mod live_coding;
pub mod log_tail;
pub mod modules;
pub mod project;
pub mod remote;
pub mod source_access;
mod window;

pub use project::{LaunchOptions, UnrealProject, UnrealProvider};
pub use window::{focus_process_window, minimize_live_coding_console};

use fennec_core::{Module, ModuleManifest, ProjectProvider, SettingField, SettingKind};
use std::sync::Arc;

pub const MODULE_ID: &str = "unreal";

/// Setting keys of the `unreal` module.
pub mod settings {
    /// `live_coding` | `ask` | `fail` (spec, "Build & run").
    pub const BUILD_WHILE_EDITOR_OPEN: &str = "build_while_editor_open";
    /// Enable Python Remote Execution on editors Fennec launches.
    pub const REMOTE_EXECUTION: &str = "remote_execution";
    /// Follow editor sessions started outside Fennec.
    pub const FOLLOW_EXTERNAL_SESSIONS: &str = "follow_external_sessions";
}

static MANIFEST: ModuleManifest = ModuleManifest {
    id: MODULE_ID,
    name: "modules.unreal.name",
    description: "modules.unreal.description",
    default_enabled: true,
    dependencies: &[],
};

pub struct UnrealModule {
    pub options: Arc<LaunchOptions>,
}

impl Default for UnrealModule {
    fn default() -> Self {
        let options = Arc::new(LaunchOptions::default());
        options
            .remote_execution
            .store(true, std::sync::atomic::Ordering::Relaxed);
        Self { options }
    }
}

impl Module for UnrealModule {
    fn manifest(&self) -> &ModuleManifest {
        &MANIFEST
    }

    fn settings_schema(&self) -> Vec<SettingField> {
        vec![
            SettingField {
                key: settings::BUILD_WHILE_EDITOR_OPEN,
                hidden: false,
                kind: SettingKind::Choice {
                    default: "live_coding".into(),
                    options: vec!["live_coding".into(), "ask".into(), "fail".into()],
                },
            },
            SettingField {
                key: settings::REMOTE_EXECUTION,
                hidden: false,
                kind: SettingKind::Bool { default: true },
            },
            SettingField {
                key: settings::FOLLOW_EXTERNAL_SESSIONS,
                hidden: false,
                kind: SettingKind::Bool { default: true },
            },
        ]
    }

    fn project_providers(&self) -> Vec<Arc<dyn ProjectProvider>> {
        vec![Arc::new(UnrealProvider {
            options: self.options.clone(),
        })]
    }
}

//! Fennec core: the module system, the [`ProjectProvider`] contract and the
//! rules that turn "open this path" into a project.

mod module;
mod project;
mod resolve;

pub use module::{Module, ModuleError, ModuleManifest, ModuleRegistry, SettingField, SettingKind};
pub use project::{
    Action, CommandSpec, Project, ProjectError, ProjectInfo, ProjectProvider, RunMode, Selection,
    TargetInfo, split_args,
};
pub use resolve::{Candidate, Resolution, find_project_dir, resolve_open_path};

//! `.uproject` loading and UnrealBuildTool / editor command lines.

use crate::engine::{self, EngineInstall};
use crate::remote;
use fennec_core::{
    Action, CommandSpec, Project, ProjectError, ProjectInfo, ProjectProvider, RunMode, Selection,
    TargetInfo,
};
use fennec_diagnostics::DiagnosticFormat;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
pub struct UProject {
    pub engine_association: String,
    pub plugins: Vec<PluginRef>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
pub struct PluginRef {
    pub name: String,
    pub enabled: bool,
}

impl UProject {
    pub fn parse(json: &str) -> Result<Self, ProjectError> {
        serde_json::from_str(json)
            .map_err(|e| ProjectError::Invalid(format!("invalid .uproject: {e}")))
    }

    pub fn plugin_enabled(&self, name: &str) -> bool {
        self.plugins.iter().any(|p| p.name == name && p.enabled)
    }
}

/// Targets from `Source/*.Target.cs` (`Type = TargetType.Editor;`).
pub fn find_targets(project_dir: &Path) -> Vec<TargetInfo> {
    let Ok(entries) = std::fs::read_dir(project_dir.join("Source")) else {
        return Vec::new();
    };
    let mut targets: Vec<TargetInfo> = entries
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let name = file.strip_suffix(".Target.cs")?.to_string();
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            let kind = text
                .split("TargetType.")
                .nth(1)
                .map(|rest| rest.chars().take_while(|c| c.is_alphanumeric()).collect())
                .unwrap_or_else(|| "Game".to_string());
            Some(TargetInfo { name, kind })
        })
        .collect();
    // Editor first: it is what Play builds.
    targets.sort_by_key(|t| (t.kind != "Editor", t.name.clone()));
    targets
}

pub fn host_platform() -> &'static str {
    if cfg!(windows) {
        "Win64"
    } else if cfg!(target_os = "macos") {
        "Mac"
    } else {
        "Linux"
    }
}

/// Options the `unreal` module passes to loaded projects.
#[derive(Debug, Default)]
pub struct LaunchOptions {
    /// Enable Python Remote Execution on editors Fennec launches (ADR-0004).
    pub remote_execution: AtomicBool,
}

pub struct UnrealProvider {
    pub options: Arc<LaunchOptions>,
}

impl ProjectProvider for UnrealProvider {
    fn id(&self) -> &'static str {
        "unreal"
    }

    fn detect(&self, file: &Path) -> Option<u8> {
        file.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("uproject"))
            .then_some(100)
    }

    fn load(&self, file: &Path) -> Result<Box<dyn Project>, ProjectError> {
        let uproject = UProject::parse(&std::fs::read_to_string(file)?)?;
        let registered = engine::registered_engines();
        let root = file.parent().unwrap_or(Path::new(".")).to_path_buf();
        let engine = engine::locate(&uproject.engine_association, &root, &registered)
            .ok_or_else(|| ProjectError::EngineNotFound(uproject.engine_association.clone()))?;
        Ok(Box::new(UnrealProject::new(
            file.to_path_buf(),
            engine,
            find_targets(&root),
            self.options.clone(),
        )))
    }
}

pub struct UnrealProject {
    info: ProjectInfo,
    pub engine: EngineInstall,
    options: Arc<LaunchOptions>,
}

impl UnrealProject {
    pub fn new(
        file: PathBuf,
        engine: EngineInstall,
        mut targets: Vec<TargetInfo>,
        options: Arc<LaunchOptions>,
    ) -> Self {
        let root = file.parent().unwrap_or(Path::new(".")).to_path_buf();
        let name = file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if targets.is_empty() {
            // Blueprint-only project: the editor target still exists.
            targets.push(TargetInfo {
                name: format!("{name}Editor"),
                kind: "Editor".into(),
            });
        }
        let mut configurations: Vec<String> = ["DebugGame", "Development", "Shipping"]
            .map(String::from)
            .to_vec();
        if !engine.installed_build {
            configurations.insert(0, "Debug".into());
            configurations.push("Test".into());
        }
        let editor_target = targets
            .iter()
            .find(|t| t.kind == "Editor")
            .unwrap_or(&targets[0])
            .name
            .clone();
        let info = ProjectInfo {
            provider: "unreal",
            name,
            root,
            file,
            engine: Some(engine.description()),
            configurations,
            platforms: vec![host_platform().into()],
            targets,
            run_modes: vec![RunMode::Editor, RunMode::Game],
            default_selection: Selection {
                configuration: "Development".into(),
                platform: host_platform().into(),
                target: editor_target,
            },
        };
        Self {
            info,
            engine,
            options,
        }
    }

    pub fn log_file(&self) -> PathBuf {
        self.info
            .root
            .join("Saved/Logs")
            .join(format!("{}.log", self.info.name))
    }

    /// Whether this project's editor runs (`None`: cannot be told).
    pub fn editor_running(&self) -> Option<bool> {
        crate::editor_process::editor_running(&self.info.file, &self.log_file())
    }

    pub fn game_log_file(&self) -> PathBuf {
        self.info
            .root
            .join("Saved/Logs")
            .join(format!("{}-Fennec-Game.log", self.info.name))
    }

    pub fn editor_target(&self) -> &str {
        let t = &self.info.targets;
        &t.iter().find(|t| t.kind == "Editor").unwrap_or(&t[0]).name
    }

    fn build_script(&self) -> PathBuf {
        let b = self.engine.root.join("Engine/Build/BatchFiles");
        if cfg!(windows) {
            b.join("Build.bat")
        } else if cfg!(target_os = "macos") {
            b.join("Mac/Build.sh")
        } else {
            b.join("Linux/Build.sh")
        }
    }

    /// UBT command (`Build.bat` / `Build.sh`) with English diagnostics.
    fn ubt(&self, args: Vec<String>) -> CommandSpec {
        CommandSpec::new(self.build_script(), &self.info.root)
            .args(args)
            .env("VSLANG", "1033")
            .env("DOTNET_CLI_UI_LANGUAGE", "en")
    }

    fn editor_exe(&self, configuration: &str) -> PathBuf {
        let dir = self
            .engine
            .root
            .join("Engine/Binaries")
            .join(host_platform());
        let suffix = match configuration {
            "Debug" | "DebugGame" => format!("-{}-{configuration}", host_platform()),
            _ => String::new(),
        };
        let name = format!("UnrealEditor{suffix}");
        if cfg!(windows) {
            dir.join(format!("{name}.exe"))
        } else if cfg!(target_os = "macos") {
            dir.join(format!("{name}.app/Contents/MacOS/{name}"))
        } else {
            dir.join(name)
        }
    }

    /// `Build.bat -projectfiles`: same as GenerateProjectFiles.bat.
    pub fn regenerate_project_files(&self) -> CommandSpec {
        let mut args = vec![
            "-projectfiles".into(),
            format!("-project={}", self.info.file.display()),
            "-game".into(),
            "-progress".into(),
        ];
        if self.engine.installed_build {
            args.push("-rocket".into());
        }
        self.ubt(args)
    }
}

impl Project for UnrealProject {
    fn info(&self) -> &ProjectInfo {
        &self.info
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn command(&self, action: Action, sel: &Selection) -> Result<CommandSpec, ProjectError> {
        let ubt_args = |target: &str, extra: Option<&str>| {
            let mut a = vec![
                target.to_string(),
                sel.platform.clone(),
                sel.configuration.clone(),
                format!("-Project={}", self.info.file.display()),
                "-WaitMutex".into(),
                "-FromMsBuild".into(),
            ];
            a.extend(extra.map(String::from));
            a
        };
        Ok(match action {
            Action::Build => self.ubt(ubt_args(&sel.target, None)),
            Action::Rebuild => self.ubt(ubt_args(&sel.target, Some("-Rebuild"))),
            Action::Clean => self.ubt(ubt_args(&sel.target, Some("-Clean"))),
            Action::Run { mode } => {
                let mut spec =
                    CommandSpec::new(self.editor_exe(&sel.configuration), &self.info.root)
                        .arg(self.info.file.display().to_string());
                spec.format = DiagnosticFormat::UnrealLog;
                spec.kill_on_exit = false;
                spec.hide_window = false;
                match mode {
                    RunMode::Game => {
                        let log = self.game_log_file();
                        spec = spec.arg("-game").arg(format!("-abslog={}", log.display()));
                        spec.log_file = Some(log);
                    }
                    RunMode::Editor | RunMode::Default => {
                        spec.log_file = Some(self.log_file());
                    }
                }
                if self.options.remote_execution.load(Ordering::Relaxed) {
                    spec = spec.args(remote::launch_args());
                }
                spec
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(installed: bool, remote: bool) -> (tempfile::TempDir, UnrealProject) {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("Game/Bastion.uproject");
        std::fs::create_dir_all(t.path().join("Game/Source")).unwrap();
        std::fs::write(
            t.path().join("Game/Source/Bastion.Target.cs"),
            "Type = TargetType.Game;",
        )
        .unwrap();
        std::fs::write(
            t.path().join("Game/Source/BastionEditor.Target.cs"),
            "public BastionEditorTarget(TargetInfo Target) : base(Target) { Type = TargetType.Editor; }",
        )
        .unwrap();
        let engine = EngineInstall {
            root: t.path().join("UE"),
            association: "Powerz_UE5.7".into(),
            version: Some("5.7.4".into()),
            installed_build: installed,
        };
        let opts = Arc::new(LaunchOptions {
            remote_execution: AtomicBool::new(remote),
        });
        let targets = find_targets(&t.path().join("Game"));
        (t, UnrealProject::new(file, engine, targets, opts))
    }

    #[test]
    fn targets_editor_first_and_configs_for_installed_build() {
        let (_t, p) = project(true, false);
        let names: Vec<_> = p
            .info()
            .targets
            .iter()
            .map(|t| (t.name.as_str(), t.kind.as_str()))
            .collect();
        assert_eq!(
            names,
            vec![("BastionEditor", "Editor"), ("Bastion", "Game")]
        );
        assert_eq!(
            p.info().configurations,
            vec!["DebugGame", "Development", "Shipping"]
        );
        assert_eq!(p.info().default_selection.target, "BastionEditor");
        let (_t2, src) = project(false, false);
        assert!(src.info().configurations.contains(&"Debug".to_string()));
    }

    #[test]
    fn build_rebuild_clean_commands() {
        let (_t, p) = project(true, false);
        let sel = p.info().default_selection.clone();
        let b = p.command(Action::Build, &sel).unwrap();
        assert!(b.program.ends_with(if cfg!(windows) {
            "Build.bat"
        } else {
            "Build.sh"
        }));
        assert_eq!(
            &b.args[..3],
            &["BastionEditor", host_platform(), "Development"]
        );
        assert!(
            b.args
                .iter()
                .any(|a| a.starts_with("-Project=") && a.ends_with("Bastion.uproject"))
        );
        assert!(b.args.contains(&"-WaitMutex".to_string()));
        assert!(b.env.contains(&("VSLANG".into(), "1033".into())));
        assert!(b.kill_on_exit && b.hide_window);
        assert_eq!(
            p.command(Action::Rebuild, &sel)
                .unwrap()
                .args
                .last()
                .unwrap(),
            "-Rebuild"
        );
        assert_eq!(
            p.command(Action::Clean, &sel).unwrap().args.last().unwrap(),
            "-Clean"
        );
    }

    #[test]
    fn run_editor_follows_log_and_survives_fennec() {
        let (_t, p) = project(true, true);
        let sel = p.info().default_selection.clone();
        let r = p
            .command(
                Action::Run {
                    mode: RunMode::Editor,
                },
                &sel,
            )
            .unwrap();
        assert!(r.program.to_string_lossy().contains("UnrealEditor"));
        assert!(r.args[0].ends_with("Bastion.uproject"));
        assert!(!r.kill_on_exit && !r.hide_window);
        assert!(
            r.log_file
                .as_ref()
                .unwrap()
                .ends_with("Saved/Logs/Bastion.log")
        );
        assert!(
            r.args
                .iter()
                .any(|a| a == "-EnablePlugins=PythonScriptPlugin")
        );
        assert_eq!(r.format, DiagnosticFormat::UnrealLog);
        let with_args = p.with_launch_args(r.clone(), &["-binnedmalloc3".into()]);
        assert_eq!(with_args.args.last().unwrap(), "-binnedmalloc3");
    }

    #[test]
    fn run_game_uses_its_own_log_and_debuggame_exe() {
        let (_t, p) = project(true, false);
        let mut sel = p.info().default_selection.clone();
        sel.configuration = "DebugGame".into();
        let r = p
            .command(
                Action::Run {
                    mode: RunMode::Game,
                },
                &sel,
            )
            .unwrap();
        assert!(
            r.program
                .to_string_lossy()
                .contains(&format!("UnrealEditor-{}-DebugGame", host_platform()))
        );
        assert!(r.args.contains(&"-game".to_string()));
        assert!(
            r.args
                .iter()
                .any(|a| a.starts_with("-abslog=") && a.ends_with("Bastion-Fennec-Game.log"))
        );
        assert!(!r.args.iter().any(|a| a.contains("PythonScriptPlugin")));
    }

    #[test]
    fn regenerate_project_files_for_installed_engine() {
        let (_t, p) = project(true, false);
        let r = p.regenerate_project_files();
        assert_eq!(r.args[0], "-projectfiles");
        assert!(r.args.contains(&"-rocket".to_string()));
    }

    #[test]
    fn uproject_parsing() {
        let u = UProject::parse(r#"{"FileVersion":3,"EngineAssociation":"Powerz_UE5.7","Plugins":[{"Name":"PythonScriptPlugin","Enabled":true}]}"#).unwrap();
        assert_eq!(u.engine_association, "Powerz_UE5.7");
        assert!(u.plugin_enabled("PythonScriptPlugin"));
        assert!(UProject::parse("{nope").is_err());
    }
}

//! The contract every project type implements.
//!
//! Providers never spawn processes: they describe them with [`CommandSpec`],
//! which keeps all Unreal / .NET logic testable without any toolchain.

use fennec_diagnostics::DiagnosticFormat;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("{0}")]
    Invalid(String),
    #[error("engine not found: {0}")]
    EngineNotFound(String),
    #[error("unsupported action: {0}")]
    Unsupported(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Detects and loads one kind of project (Unreal, .NET, later CMake...).
pub trait ProjectProvider: Send + Sync {
    /// Stable id, also the id of the module that contributes it.
    fn id(&self) -> &'static str;

    /// Confidence (higher wins) that `file` is a project root file this
    /// provider handles, e.g. 100 for `.uproject`, 50 for `.sln`.
    fn detect(&self, file: &Path) -> Option<u8>;

    fn load(&self, file: &Path) -> Result<Box<dyn Project>, ProjectError>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TargetInfo {
    pub name: String,
    /// `Editor`, `Game`, `Client`, `Server`, `Program`, or `Exe` for .NET.
    pub kind: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum RunMode {
    /// Unreal editor.
    Editor,
    /// Unreal standalone game (`-game`).
    Game,
    /// The project's own executable (.NET).
    Default,
}

/// Everything the UI needs to render the toolbar for a project.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ProjectInfo {
    pub provider: &'static str,
    pub name: String,
    pub root: PathBuf,
    pub file: PathBuf,
    /// Human readable engine / SDK description, e.g. `Powerz_UE5.7 (5.7.4)`.
    pub engine: Option<String>,
    pub configurations: Vec<String>,
    pub platforms: Vec<String>,
    pub targets: Vec<TargetInfo>,
    pub run_modes: Vec<RunMode>,
    pub default_selection: Selection,
}

/// The toolbar choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Selection {
    pub configuration: String,
    pub platform: String,
    pub target: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Action {
    Build,
    Rebuild,
    Clean,
    Run { mode: RunMode },
}

/// A process to start, fully described.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    pub format: DiagnosticFormat,
    /// Kill the process if Fennec exits (true for builds, false for the editor).
    pub kill_on_exit: bool,
    /// Log file this process writes, to follow instead of stdout.
    pub log_file: Option<PathBuf>,
    /// Hide the console window on Windows (true for command-line tools).
    pub hide_window: bool,
}

impl CommandSpec {
    pub fn new(program: impl Into<PathBuf>, cwd: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: cwd.into(),
            env: Vec::new(),
            format: DiagnosticFormat::Compiler,
            kill_on_exit: true,
            log_file: None,
            hide_window: true,
        }
    }

    pub fn arg(mut self, a: impl Into<String>) -> Self {
        self.args.push(a.into());
        self
    }

    pub fn args<I, S>(mut self, it: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args.extend(it.into_iter().map(Into::into));
        self
    }

    pub fn env(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.env.push((k.into(), v.into()));
        self
    }

    /// Command line for display in the console.
    pub fn display(&self) -> String {
        let quote = |s: &str| {
            if s.contains(' ') && !s.starts_with('"') {
                format!("\"{s}\"")
            } else {
                s.to_string()
            }
        };
        std::iter::once(quote(&self.program.to_string_lossy()))
            .chain(self.args.iter().map(|a| quote(a)))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// A loaded project.
pub trait Project: Send + Sync {
    fn info(&self) -> &ProjectInfo;

    /// Describes the process for `action`. Running is the core's job.
    fn command(&self, action: Action, selection: &Selection) -> Result<CommandSpec, ProjectError>;

    /// Access to the concrete type, for module-specific features.
    fn as_any(&self) -> &dyn std::any::Any;

    /// Adds the user's launch arguments to a run command. By default they
    /// go at the end of the command line.
    fn with_launch_args(&self, spec: CommandSpec, args: &[String]) -> CommandSpec {
        spec.args(args.iter().cloned())
    }
}

/// Splits a command line typed by the user into arguments: whitespace
/// separates them, double quotes group (`-ExecCmds="a b"` stays one).
pub fn split_args(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_arg = false;
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                in_arg = true;
            }
            c if c.is_whitespace() && !quoted => {
                if in_arg {
                    args.push(std::mem::take(&mut cur));
                    in_arg = false;
                }
            }
            c => {
                cur.push(c);
                in_arg = true;
            }
        }
    }
    if in_arg {
        args.push(cur);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_quotes_paths_with_spaces() {
        let c = CommandSpec::new(r"C:\Program Files\dotnet\dotnet.exe", ".")
            .args(["build", r"C:\My Apps\App.sln"]);
        assert_eq!(
            c.display(),
            r#""C:\Program Files\dotnet\dotnet.exe" build "C:\My Apps\App.sln""#
        );
    }

    #[test]
    fn split_args_handles_spaces_and_quotes() {
        assert_eq!(
            split_args("  -binnedmalloc3   -log "),
            vec!["-binnedmalloc3", "-log"]
        );
        assert_eq!(
            split_args(r#"-ExecCmds="stat fps" "C:\My Maps\A.umap" """#),
            vec!["-ExecCmds=stat fps", r"C:\My Maps\A.umap", ""]
        );
        assert!(split_args("   ").is_empty());
    }

    #[test]
    fn action_serializes_with_kind_tag() {
        let a: Action = serde_json::from_str(r#"{"kind":"run","mode":"editor"}"#).unwrap();
        assert_eq!(
            a,
            Action::Run {
                mode: RunMode::Editor
            }
        );
        let b: Action = serde_json::from_str(r#"{"kind":"build"}"#).unwrap();
        assert_eq!(b, Action::Build);
    }
}

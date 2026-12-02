//! The `dotnet` module: `.sln`, `.slnx` and SDK-style projects, built and run
//! with the `dotnet` CLI.

use fennec_core::{
    Action, CommandSpec, Module, ModuleManifest, Project, ProjectError, ProjectInfo,
    ProjectProvider, RunMode, Selection, TargetInfo,
};
use fennec_diagnostics::DiagnosticFormat;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

pub const MODULE_ID: &str = "dotnet";

const PROJECT_EXTS: &[&str] = &["csproj", "fsproj", "vbproj"];

fn ext(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Project files listed in a `.sln` (classic text format).
pub fn parse_sln(text: &str, sln_dir: &Path) -> Vec<PathBuf> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r#"(?m)^Project\("\{[^}]+\}"\)\s*=\s*"[^"]*",\s*"([^"]+)""#).expect("sln regex")
    });
    re.captures_iter(text)
        .map(|c| sln_dir.join(c[1].replace('\\', "/")))
        .filter(|p| PROJECT_EXTS.contains(&ext(p).as_str()))
        .collect()
}

/// Project files listed in a `.slnx` (XML format).
pub fn parse_slnx(text: &str, sln_dir: &Path) -> Vec<PathBuf> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r#"<Project\s+Path="([^"]+)""#).expect("slnx regex"));
    re.captures_iter(text)
        .map(|c| sln_dir.join(c[1].replace('\\', "/")))
        .filter(|p| PROJECT_EXTS.contains(&ext(p).as_str()))
        .collect()
}

/// Whether a project produces something `dotnet run` can start.
pub fn is_runnable(project_xml: &str) -> bool {
    static OUT: OnceLock<Regex> = OnceLock::new();
    let out = OUT.get_or_init(|| {
        Regex::new(r"(?i)<OutputType>\s*(\w+)\s*</OutputType>").expect("output regex")
    });
    if let Some(c) = out.captures(project_xml) {
        return matches!(c[1].to_ascii_lowercase().as_str(), "exe" | "winexe");
    }
    // Web and worker SDKs default to an executable.
    project_xml.contains("Microsoft.NET.Sdk.Web")
        || project_xml.contains("Microsoft.NET.Sdk.Worker")
}

pub struct DotnetProvider;

impl ProjectProvider for DotnetProvider {
    fn id(&self) -> &'static str {
        MODULE_ID
    }

    fn detect(&self, file: &Path) -> Option<u8> {
        match ext(file).as_str() {
            "sln" | "slnx" => Some(50),
            e if PROJECT_EXTS.contains(&e) => Some(40),
            _ => None,
        }
    }

    fn load(&self, file: &Path) -> Result<Box<dyn Project>, ProjectError> {
        let dir = file.parent().unwrap_or(Path::new(".")).to_path_buf();
        let text = std::fs::read_to_string(file)?;
        let projects = match ext(file).as_str() {
            "sln" => parse_sln(&text, &dir),
            "slnx" => parse_slnx(&text, &dir),
            _ => vec![file.to_path_buf()],
        };
        let runnable = projects
            .iter()
            .filter(|p| std::fs::read_to_string(p).is_ok_and(|x| is_runnable(&x)))
            .cloned()
            .collect();
        Ok(Box::new(DotnetProject::new(file.to_path_buf(), runnable)))
    }
}

pub struct DotnetProject {
    info: ProjectInfo,
    /// Runnable projects; `Selection::target` is one of their names.
    runnable: Vec<PathBuf>,
}

fn stem(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl DotnetProject {
    pub fn new(file: PathBuf, runnable: Vec<PathBuf>) -> Self {
        let root = file.parent().unwrap_or(Path::new(".")).to_path_buf();
        let targets: Vec<TargetInfo> = runnable
            .iter()
            .map(|p| TargetInfo {
                name: stem(p),
                kind: "Exe".into(),
            })
            .collect();
        let info = ProjectInfo {
            provider: MODULE_ID,
            name: stem(&file),
            root,
            file,
            engine: None,
            configurations: vec!["Debug".into(), "Release".into()],
            platforms: vec!["Any CPU".into()],
            default_selection: Selection {
                configuration: "Debug".into(),
                platform: "Any CPU".into(),
                target: targets.first().map(|t| t.name.clone()).unwrap_or_default(),
            },
            run_modes: if targets.is_empty() {
                vec![]
            } else {
                vec![RunMode::Default]
            },
            targets,
        };
        Self { info, runnable }
    }

    fn dotnet(&self, verb: &str) -> CommandSpec {
        CommandSpec::new("dotnet", &self.info.root)
            .arg(verb)
            .env("DOTNET_CLI_UI_LANGUAGE", "en")
            .env("DOTNET_NOLOGO", "1")
            .env("MSBUILDTERMINALLOGGER", "off")
    }
}

impl Project for DotnetProject {
    fn info(&self) -> &ProjectInfo {
        &self.info
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    /// `dotnet run` passes what follows `--` to the program.
    fn with_launch_args(&self, spec: CommandSpec, args: &[String]) -> CommandSpec {
        if args.is_empty() {
            return spec;
        }
        spec.arg("--").args(args.iter().cloned())
    }

    fn command(&self, action: Action, sel: &Selection) -> Result<CommandSpec, ProjectError> {
        let file = self.info.file.display().to_string();
        let common = [
            "-c".to_string(),
            sel.configuration.clone(),
            "--tl:off".into(),
            "-nologo".into(),
        ];
        let build_flags = ["-clp:NoSummary", "-p:GenerateFullPaths=true"];
        Ok(match action {
            Action::Build => self
                .dotnet("build")
                .arg(file)
                .args(common)
                .args(build_flags),
            Action::Rebuild => self
                .dotnet("build")
                .arg(file)
                .args(common)
                .args(build_flags)
                .arg("--no-incremental"),
            Action::Clean => self.dotnet("clean").arg(file).args(common),
            Action::Run { .. } => {
                let target = self
                    .runnable
                    .iter()
                    .find(|p| stem(p) == sel.target)
                    .ok_or_else(|| {
                        ProjectError::Unsupported("no runnable project selected".into())
                    })?;
                let mut spec = self
                    .dotnet("run")
                    .arg("--project")
                    .arg(target.display().to_string())
                    .args([
                        "-c".to_string(),
                        sel.configuration.clone(),
                        "--no-build".into(),
                    ]);
                spec.format = DiagnosticFormat::None;
                spec
            }
        })
    }
}

static MANIFEST: ModuleManifest = ModuleManifest {
    id: MODULE_ID,
    name: "modules.dotnet.name",
    description: "modules.dotnet.description",
    default_enabled: true,
    dependencies: &[],
};

#[derive(Default)]
pub struct DotnetModule;

impl Module for DotnetModule {
    fn manifest(&self) -> &ModuleManifest {
        &MANIFEST
    }

    fn project_providers(&self) -> Vec<Arc<dyn ProjectProvider>> {
        vec![Arc::new(DotnetProvider)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLN: &str = r#"
Microsoft Visual Studio Solution File, Format Version 12.00
Project("{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}") = "App", "src\App\App.csproj", "{11111111-1111-1111-1111-111111111111}"
EndProject
Project("{2150E333-8FDC-42A3-9474-1A3956D46DE8}") = "Solution Items", "Solution Items", "{22222222-2222-2222-2222-222222222222}"
EndProject
Project("{9A19103F-16F7-4668-BE54-9A1E7A4F7556}") = "Lib", "src\Lib\Lib.csproj", "{33333333-3333-3333-3333-333333333333}"
EndProject
"#;

    #[test]
    fn parses_sln_and_skips_folders() {
        let p = parse_sln(SLN, Path::new("/s"));
        assert_eq!(
            p,
            vec![
                PathBuf::from("/s/src/App/App.csproj"),
                PathBuf::from("/s/src/Lib/Lib.csproj")
            ]
        );
    }

    #[test]
    fn parses_slnx() {
        let x = r#"<Solution><Folder Name="/src/"><Project Path="src/App/App.csproj" /></Folder><Project Path="tools\Tool.fsproj"/></Solution>"#;
        assert_eq!(parse_slnx(x, Path::new("/s")).len(), 2);
    }

    #[test]
    fn runnable_detection() {
        assert!(is_runnable(
            "<PropertyGroup><OutputType>Exe</OutputType></PropertyGroup>"
        ));
        assert!(is_runnable("<OutputType>WinExe</OutputType>"));
        assert!(!is_runnable("<OutputType>Library</OutputType>"));
        assert!(!is_runnable(
            r#"<Project Sdk="Microsoft.NET.Sdk"></Project>"#
        ));
        assert!(is_runnable(
            r#"<Project Sdk="Microsoft.NET.Sdk.Web"></Project>"#
        ));
    }

    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    #[test]
    fn loads_solution_and_builds_commands() {
        let t = tempfile::tempdir().unwrap();
        let sln = t.path().join("Game.sln");
        write(&sln, SLN);
        write(
            &t.path().join("src/App/App.csproj"),
            "<OutputType>Exe</OutputType>",
        );
        write(
            &t.path().join("src/Lib/Lib.csproj"),
            "<OutputType>Library</OutputType>",
        );
        let p = DotnetProvider.load(&sln).unwrap();
        let info = p.info();
        assert_eq!(
            info.targets,
            vec![TargetInfo {
                name: "App".into(),
                kind: "Exe".into()
            }]
        );
        let sel = info.default_selection.clone();

        let b = p.command(Action::Build, &sel).unwrap();
        assert_eq!(b.program, PathBuf::from("dotnet"));
        assert_eq!(b.args[0], "build");
        assert!(b.args[1].ends_with("Game.sln"));
        for flag in ["--tl:off", "-p:GenerateFullPaths=true", "-clp:NoSummary"] {
            assert!(b.args.iter().any(|a| a == flag), "missing {flag}");
        }
        assert!(
            p.command(Action::Rebuild, &sel)
                .unwrap()
                .args
                .contains(&"--no-incremental".into())
        );
        assert_eq!(p.command(Action::Clean, &sel).unwrap().args[0], "clean");

        let r = p
            .command(
                Action::Run {
                    mode: RunMode::Default,
                },
                &sel,
            )
            .unwrap();
        assert_eq!(r.args[0], "run");
        assert!(r.args[2].ends_with("App.csproj"));
        assert!(r.args.contains(&"--no-build".into()));
        let with_args = p.with_launch_args(r.clone(), &["--port".into(), "80".into()]);
        assert_eq!(with_args.args[r.args.len()..], ["--", "--port", "80"]);
        assert_eq!(p.with_launch_args(r.clone(), &[]), r);
    }

    #[test]
    fn library_only_project_cannot_run() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("Lib.csproj");
        write(&f, "<OutputType>Library</OutputType>");
        let p = DotnetProvider.load(&f).unwrap();
        assert!(p.info().run_modes.is_empty());
        assert!(
            p.command(
                Action::Run {
                    mode: RunMode::Default
                },
                &p.info().default_selection
            )
            .is_err()
        );
    }
}

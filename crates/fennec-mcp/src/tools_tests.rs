use super::*;
use fennec_diagnostics::{Diagnostic, Location};

/// A fake app with fixed answers.
#[derive(Default)]
struct Fake {
    projects: Vec<ProjectView>,
    problems: Vec<Problem>,
    output: Option<Vec<String>>,
    index_on: bool,
    prepared: bool,
}

fn unreal(name: &str, root: &str, log: Option<PathBuf>) -> ProjectView {
    ProjectView {
        name: name.into(),
        root: PathBuf::from(root),
        kind: "unreal".into(),
        editor_running: Some(true),
        log_file: log,
    }
}

impl Workspace for Fake {
    fn projects(&self) -> Vec<ProjectView> {
        self.projects.clone()
    }

    fn problems(&self, _root: &Path) -> Vec<Problem> {
        self.problems.clone()
    }

    fn output(&self, _root: &Path, pane: OutputPane) -> Option<Vec<String>> {
        if pane == OutputPane::Run {
            return None;
        }
        self.output.clone()
    }

    fn find_definition(&self, root: &Path, name: &str) -> Result<Vec<SymbolLocation>, String> {
        if !self.index_on {
            return Err("The code index is off.".into());
        }
        if name != "AHero::Jump" {
            return Ok(Vec::new());
        }
        Ok(vec![SymbolLocation {
            path: root.join("Source/Hero.cpp"),
            line: 42,
            kind: "method".into(),
            qualified_name: "AHero::Jump".into(),
            is_definition: true,
        }])
    }

    fn who_includes(&self, root: &Path, file: &Path) -> Result<Vec<IncludeLine>, String> {
        assert!(file.is_absolute() || file.starts_with(root));
        Ok(vec![IncludeLine {
            path: root.join("Source/Game.cpp"),
            line: 3,
            include: "\"Hero.h\"".into(),
        }])
    }

    fn outline(&self, _root: &Path, file: &Path) -> Result<Vec<OutlineRow>, String> {
        assert!(file.ends_with("Source/Hero.h"), "{}", file.display());
        Ok(vec![
            OutlineRow {
                label: "AHero".into(),
                kind: "class".into(),
                line: 10,
                depth: 0,
                is_definition: true,
            },
            OutlineRow {
                label: "Jump".into(),
                kind: "method".into(),
                line: 14,
                depth: 1,
                is_definition: false,
            },
        ])
    }

    fn semantic_search(&self, root: &Path, query: &str) -> Result<Vec<SearchHit>, String> {
        if !self.prepared {
            return Err("Semantic search is not prepared.".into());
        }
        Ok(vec![SearchHit {
            path: root.join("Source/Health.cpp"),
            line: 20,
            end_line: 35,
            name: format!("UHealth::Damage ({query})"),
            kind: "method".into(),
            score: 0.81,
            excerpt: vec!["void UHealth::Damage(float Amount)".into()],
        }])
    }
}

fn one_project() -> Fake {
    Fake {
        projects: vec![unreal("Hero", "C:/Work/Hero", None)],
        ..Default::default()
    }
}

fn problem(id: u64, severity: Severity, source: ProblemSource, message: &str) -> Problem {
    let mut d = Diagnostic::new(severity, message);
    d.location = Some(Location {
        file: PathBuf::from("C:/Work/Hero/Source/Hero.cpp"),
        line: 12,
        column: None,
    });
    Problem {
        id,
        source,
        diagnostic: d,
        count: 1,
        first_seen: id,
        last_seen: id,
    }
}

fn run(ws: &Fake, tool: &str, args: Value) -> ToolOutcome {
    execute(ws, tool, &args)
}

#[test]
fn no_project_open_is_a_clear_error() {
    let out = run(&Fake::default(), "problems", json!({}));
    assert!(out.is_error);
    assert!(out.text.contains("No project is open"));
    let out = run(&Fake::default(), "list_projects", json!({}));
    assert!(!out.is_error);
}

#[test]
fn project_defaults_to_the_only_one_and_is_required_among_several() {
    let mut ws = one_project();
    assert!(!run(&ws, "problems", json!({})).is_error);
    ws.projects.push(unreal("Lyra", "C:/Work/Lyra", None));
    let out = run(&ws, "problems", json!({}));
    assert!(out.is_error);
    assert!(out.text.contains("Hero") && out.text.contains("Lyra"));
    // By name, by root, by a path inside it.
    for p in ["lyra", "C:\\Work\\Lyra\\", "C:/Work/Lyra/Source/X.cpp"] {
        let out = run(&ws, "problems", json!({ "project": p }));
        assert!(!out.is_error, "{p}: {}", out.text);
        assert!(out.text.contains("Lyra"), "{p}");
    }
    let out = run(&ws, "problems", json!({ "project": "Nope" }));
    assert!(out.is_error && out.text.contains("Nope"));
}

#[test]
fn list_projects_shows_kind_root_and_editor() {
    let out = run(&one_project(), "list_projects", json!({}));
    assert!(out.text.contains("**Hero** (unreal)"));
    assert!(out.text.contains("C:/Work/Hero"));
    assert!(out.text.contains("editor running"));
}

#[test]
fn problems_are_filtered_sorted_and_located() {
    let mut ws = one_project();
    let mut repeated = problem(1, Severity::Warning, ProblemSource::Editor, "Health is low");
    repeated.count = 3;
    let mut crash = problem(2, Severity::Crash, ProblemSource::Run, "Assertion failed");
    crash.diagnostic.details = vec!["Hero.cpp:12 AHero::Tick".into()];
    let mut build = problem(
        3,
        Severity::Error,
        ProblemSource::Build,
        "undeclared identifier",
    );
    build.diagnostic.code = Some("C2065".into());
    ws.problems = vec![repeated, crash, build];

    let out = run(&ws, "problems", json!({}));
    assert!(!out.is_error);
    let crash_at = out.text.find("Assertion failed").unwrap();
    let error_at = out.text.find("undeclared").unwrap();
    let warn_at = out.text.find("Health is low").unwrap();
    assert!(crash_at < error_at && error_at < warn_at, "{}", out.text);
    assert!(out.text.contains("(×3)"));
    assert!(out.text.contains("`C2065`"));
    assert!(out.text.contains("C:/Work/Hero/Source/Hero.cpp:12"));
    assert!(out.text.contains("AHero::Tick"));

    let out = run(&ws, "problems", json!({ "min_severity": "error" }));
    assert!(!out.text.contains("Health is low"));
    let out = run(&ws, "problems", json!({ "source": "build" }));
    assert!(out.text.contains("undeclared") && !out.text.contains("Assertion"));
    let out = run(&ws, "problems", json!({ "source": "disk" }));
    assert!(out.is_error);
}

#[test]
fn editor_log_reads_the_file_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("Hero.log");
    std::fs::write(
        &log,
        "LogTemp: Warning: low\nLogTemp: Display: hello\nLogNet: Error: lost connection\n",
    )
    .unwrap();
    let ws = Fake {
        projects: vec![unreal("Hero", "C:/Work/Hero", Some(log.clone()))],
        ..Default::default()
    };
    let out = run(&ws, "editor_log", json!({ "min_level": "warning" }));
    assert!(!out.is_error, "{}", out.text);
    assert!(out.text.contains("lost connection") && !out.text.contains("hello"));
    let out = run(
        &ws,
        "editor_log",
        json!({ "category": "LogNet", "tail": 5 }),
    );
    assert!(out.text.contains("lost connection") && !out.text.contains("low"));
    assert!(run(&ws, "editor_log", json!({ "tail": 0 })).is_error);

    std::fs::remove_file(&log).unwrap();
    let out = run(&ws, "editor_log", json!({}));
    assert!(!out.is_error && out.text.contains("No editor log yet"));

    let mut ws = one_project();
    ws.projects[0].log_file = None;
    ws.projects[0].kind = "dotnet".into();
    assert!(run(&ws, "editor_log", json!({})).is_error);
}

#[test]
fn build_output_tails_the_recorded_lines() {
    let mut ws = one_project();
    let out = run(&ws, "build_output", json!({}));
    assert!(!out.is_error && out.text.contains("No build output recorded"));
    ws.output = Some((0..500).map(|i| format!("line {i}")).collect());
    let out = run(&ws, "build_output", json!({ "tail": 3 }));
    assert!(out.text.contains("line 499") && out.text.contains("line 497"));
    assert!(!out.text.contains("line 496"));
    let out = run(&ws, "build_output", json!({ "pane": "run" }));
    assert!(out.text.contains("No run output"));
}

#[test]
fn long_output_is_capped_keeping_the_end() {
    let mut ws = one_project();
    ws.output = Some(
        (0..2000)
            .map(|i| format!("{i:05} {}", "x".repeat(60)))
            .collect(),
    );
    let out = run(&ws, "build_output", json!({ "tail": 2000 }));
    assert!(out.text.chars().count() <= MAX_CHARS);
    assert!(out.text.contains("01999"));
    assert!(out.text.contains("earlier lines left out"));
}

#[test]
fn index_tools() {
    let mut ws = one_project();
    let out = run(&ws, "find_definition", json!({ "name": "AHero::Jump" }));
    assert!(out.is_error && out.text.contains("index is off"));
    ws.index_on = true;
    let out = run(&ws, "find_definition", json!({ "name": "AHero::Jump" }));
    assert!(
        out.text.contains("C:/Work/Hero/Source/Hero.cpp:42"),
        "{}",
        out.text
    );
    let out = run(&ws, "find_definition", json!({ "name": "Nope" }));
    assert!(!out.is_error && out.text.contains("not in the symbol index"));
    assert!(run(&ws, "find_definition", json!({})).is_error);

    let out = run(&ws, "who_includes", json!({ "file": "Source/Hero.h" }));
    assert!(out.text.contains("Source/Game.cpp:3"));

    let out = run(&ws, "outline", json!({ "file": "Source/Hero.h" }));
    assert!(out.text.contains("- class AHero — line 10"));
    assert!(out.text.contains("  - method Jump — line 14 (declaration)"));
}

#[test]
fn semantic_search_needs_preparation() {
    let mut ws = one_project();
    let out = run(&ws, "semantic_search", json!({ "query": "damage" }));
    assert!(out.is_error && out.text.contains("not prepared"));
    ws.prepared = true;
    let out = run(&ws, "semantic_search", json!({ "query": "damage" }));
    assert!(out.text.contains("Source/Health.cpp:20"), "{}", out.text);
    assert!(out.text.contains("void UHealth::Damage"));
}

#[test]
fn cap_cuts_on_a_line_with_a_note() {
    let text = "aaaa\nbbbb\ncccc".to_string();
    let out = cap(text.clone(), 7);
    assert!(out.starts_with("aaaa\n\n[cut at 7"));
    assert_eq!(cap(text.clone(), 100), text);
}

#[test]
fn every_defined_tool_runs() {
    for t in definitions() {
        let name = t["name"].as_str().unwrap();
        assert!(is_tool(name));
        // No panic, whatever the arguments.
        let _ = run(&Fake::default(), name, json!({ "tail": "x", "project": 3 }));
    }
    assert!(!is_tool("build"));
}

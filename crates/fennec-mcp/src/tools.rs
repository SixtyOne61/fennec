//! The read-only tools: their definitions (`tools/list`) and their answers,
//! computed in the running app against a [`Workspace`] (its open windows).
//! Answers are Markdown with `path:line` locations, capped in size.

use crate::ToolOutcome;
use crate::editor_log::{self, LogQuery};
use fennec_diagnostics::{Problem, ProblemSource, Severity};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Longest answer, in characters. Longer ones are cut with a note.
pub const MAX_CHARS: usize = 20_000;
/// Default and largest `tail` of `editor_log` / `build_output`.
pub const DEFAULT_TAIL: usize = 200;
pub const MAX_TAIL: usize = 2_000;
/// Results listed at most by the index and search tools.
const MAX_RESULTS: usize = 50;

/// A project open in a Fennec window.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectView {
    pub name: String,
    pub root: PathBuf,
    /// `unreal`, `dotnet`... or `folder` (no project file).
    pub kind: String,
    /// Whether its Unreal editor runs (`None`: not Unreal, or unknown).
    pub editor_running: Option<bool>,
    /// The editor log on disk (Unreal projects).
    pub log_file: Option<PathBuf>,
}

/// Console pane recorded for `build_output`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputPane {
    Build,
    Run,
}

/// A symbol found by the index, with an absolute path.
#[derive(Debug, Clone, PartialEq)]
pub struct SymbolLocation {
    pub path: PathBuf,
    pub line: u32,
    pub kind: String,
    pub qualified_name: String,
    pub is_definition: bool,
}

/// A line that includes a file.
#[derive(Debug, Clone, PartialEq)]
pub struct IncludeLine {
    pub path: PathBuf,
    pub line: u32,
    pub include: String,
}

/// A row of a file outline.
#[derive(Debug, Clone, PartialEq)]
pub struct OutlineRow {
    pub label: String,
    pub kind: String,
    pub line: u32,
    pub depth: u32,
    pub is_definition: bool,
}

/// A semantic search result, with an absolute path.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub path: PathBuf,
    pub line: u32,
    pub end_line: u32,
    pub name: String,
    pub kind: String,
    pub score: f32,
    pub excerpt: Vec<String>,
}

/// What the tools read from the running app. Projects are named by their
/// root (as [`ProjectView::root`] gives it). Errors are texts for the agent.
pub trait Workspace {
    fn projects(&self) -> Vec<ProjectView>;
    fn problems(&self, root: &Path) -> Vec<Problem>;
    /// The last lines of a pane; `None` when nothing is recorded.
    fn output(&self, root: &Path, pane: OutputPane) -> Option<Vec<String>>;
    /// `name` may be qualified (`AFoo::Bar`).
    fn find_definition(&self, root: &Path, name: &str) -> Result<Vec<SymbolLocation>, String>;
    /// `file` is absolute.
    fn who_includes(&self, root: &Path, file: &Path) -> Result<Vec<IncludeLine>, String>;
    /// `file` is absolute.
    fn outline(&self, root: &Path, file: &Path) -> Result<Vec<OutlineRow>, String>;
    fn semantic_search(&self, root: &Path, query: &str) -> Result<Vec<SearchHit>, String>;
}

const PROJECT_ARG: &str =
    "Project name or root folder (see list_projects). Optional when only one project is open.";

fn project_prop() -> Value {
    json!({ "type": "string", "description": PROJECT_ARG })
}

fn tool(name: &str, title: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        },
        "annotations": {
            "title": title,
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": false,
        },
    })
}

/// Tool definitions for `tools/list`.
pub fn definitions() -> Vec<Value> {
    vec![
        tool(
            "list_projects",
            "List projects",
            "Projects open in Fennec windows: name, root folder, kind (unreal, dotnet, folder) and whether the Unreal editor runs.",
            json!({}),
            &[],
        ),
        tool(
            "problems",
            "Problems",
            "Deduplicated problems of a project (build errors, editor log errors and ensures, crashes) with path:line, repeat count, message and details (call stacks).",
            json!({
                "project": project_prop(),
                "source": { "type": "string", "enum": ["build", "editor", "run"], "description": "Only problems from this source." },
                "min_severity": { "type": "string", "enum": ["info", "warning", "error", "crash"], "description": "Lowest severity listed (default: all)." },
            }),
            &[],
        ),
        tool(
            "editor_log",
            "Unreal editor log",
            "The last lines of the Unreal editor log (Saved/Logs/<Project>.log), read from disk, optionally filtered.",
            json!({
                "project": project_prop(),
                "tail": { "type": "integer", "minimum": 1, "maximum": MAX_TAIL, "default": DEFAULT_TAIL, "description": "Number of matching lines, from the end." },
                "min_level": { "type": "string", "enum": ["veryverbose", "verbose", "log", "display", "warning", "error", "fatal"], "description": "Lowest verbosity kept." },
                "category": { "type": "string", "description": "Only this log category (LogTemp...), case-insensitive." },
                "contains": { "type": "string", "description": "Only lines containing this text, case-insensitive." },
            }),
            &[],
        ),
        tool(
            "build_output",
            "Build output",
            "The last lines of the latest build (or run) started from Fennec, recorded while external agents are allowed.",
            json!({
                "project": project_prop(),
                "tail": { "type": "integer", "minimum": 1, "maximum": MAX_TAIL, "default": DEFAULT_TAIL, "description": "Number of lines, from the end." },
                "pane": { "type": "string", "enum": ["build", "run"], "default": "build", "description": "Console pane." },
            }),
            &[],
        ),
        tool(
            "find_definition",
            "Find definition",
            "Where a C++ or C# symbol is defined or declared, from Fennec's symbol index (project, and engine headers when indexed).",
            json!({
                "name": { "type": "string", "description": "Symbol name, optionally qualified (AMyActor::BeginPlay)." },
                "project": project_prop(),
            }),
            &["name"],
        ),
        tool(
            "who_includes",
            "Who includes",
            "The #include lines of the project that include a file (C++).",
            json!({
                "file": { "type": "string", "description": "File path, absolute or relative to the project root." },
                "project": project_prop(),
            }),
            &["file"],
        ),
        tool(
            "outline",
            "File outline",
            "The symbols of a file in order (classes, functions, members) with their lines.",
            json!({
                "file": { "type": "string", "description": "File path, absolute or relative to the project root." },
                "project": project_prop(),
            }),
            &["file"],
        ),
        tool(
            "semantic_search",
            "Semantic search",
            "Search the project's code by meaning with Fennec's local embedding model. Needs semantic search prepared for the project in Fennec.",
            json!({
                "query": { "type": "string", "description": "What the code does, in words." },
                "project": project_prop(),
            }),
            &["query"],
        ),
    ]
}

/// Whether `name` is one of the tools.
pub fn is_tool(name: &str) -> bool {
    definitions().iter().any(|t| t["name"] == name)
}

/// Runs `tool` against `ws`. Never panics on bad arguments: they are
/// errors for the agent.
pub fn execute(ws: &dyn Workspace, tool: &str, args: &Value) -> ToolOutcome {
    let result = match tool {
        "list_projects" => Ok(list_projects(ws)),
        "problems" => problems(ws, args),
        "editor_log" => editor_log(ws, args),
        "build_output" => build_output(ws, args),
        "find_definition" => find_definition(ws, args),
        "who_includes" => who_includes(ws, args),
        "outline" => outline(ws, args),
        "semantic_search" => semantic_search(ws, args),
        _ => Err(format!("Unknown tool `{tool}`.")),
    };
    match result {
        Ok(text) => ToolOutcome::ok(cap(text, MAX_CHARS)),
        Err(text) => ToolOutcome::error(cap(text, MAX_CHARS)),
    }
}

/// Cuts `text` to `max` characters on a line boundary, with a note.
pub fn cap(text: String, max: usize) -> String {
    if text.chars().count() <= max {
        return text;
    }
    let mut end = text.char_indices().nth(max).map_or(text.len(), |(i, _)| i);
    if let Some(nl) = text[..end].rfind('\n') {
        end = nl;
    }
    let mut out = text[..end].to_string();
    let _ = write!(
        out,
        "\n\n[cut at {max} characters: narrow the query (project, filters, tail) to see the rest]"
    );
    out
}

// ------------------------------------------------------------- arguments

fn opt_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim())),
        Some(_) => Err(format!("`{key}` must be a string.")),
    }
}

fn req_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    opt_str(args, key)?.ok_or_else(|| format!("`{key}` is required."))
}

fn tail_arg(args: &Value) -> Result<usize, String> {
    match args.get("tail") {
        None | Some(Value::Null) => Ok(DEFAULT_TAIL),
        Some(v) => v
            .as_u64()
            .filter(|&n| n >= 1)
            .map(|n| (n as usize).min(MAX_TAIL))
            .ok_or_else(|| "`tail` must be a positive integer.".into()),
    }
}

fn norm(p: &Path) -> String {
    p.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

/// The project named by the `project` argument, or the only one open.
fn pick_project(ws: &dyn Workspace, args: &Value) -> Result<ProjectView, String> {
    let projects = ws.projects();
    if projects.is_empty() {
        return Err("No project is open in Fennec.".into());
    }
    let listing = || {
        projects
            .iter()
            .map(|p| format!("- {} ({})", p.name, show(&p.root)))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let Some(wanted) = opt_str(args, "project")? else {
        if projects.len() == 1 {
            return Ok(projects[0].clone());
        }
        return Err(format!(
            "Several projects are open: pass `project` with one of them.\n{}",
            listing()
        ));
    };
    let by_name: Vec<&ProjectView> = projects
        .iter()
        .filter(|p| p.name.eq_ignore_ascii_case(wanted))
        .collect();
    if by_name.len() == 1 {
        return Ok(by_name[0].clone());
    }
    // A root folder, or a path inside a project (the deepest root wins).
    let w = norm(Path::new(wanted));
    let found = projects
        .iter()
        .filter(|p| {
            let r = norm(&p.root);
            w == r || w.starts_with(&format!("{r}/"))
        })
        .max_by_key(|p| p.root.as_os_str().len());
    found.cloned().ok_or_else(|| {
        format!(
            "No open project matches `{wanted}`. Open projects:\n{}",
            listing()
        )
    })
}

/// `file` as an absolute path: relative ones are under the project root.
fn project_file(project: &ProjectView, file: &str) -> PathBuf {
    let p = PathBuf::from(file.trim_matches('"'));
    if p.is_absolute() {
        p
    } else {
        project.root.join(p)
    }
}

/// A path as shown to the agent: `/` separators (relative paths of the
/// index are joined to Windows roots).
fn show(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn loc(path: &Path, line: u32) -> String {
    format!("{}:{line}", show(path))
}

// ----------------------------------------------------------------- tools

fn list_projects(ws: &dyn Workspace) -> String {
    let projects = ws.projects();
    if projects.is_empty() {
        return "No project is open in Fennec.".into();
    }
    let mut out = format!("# Projects open in Fennec ({})\n\n", projects.len());
    for p in projects {
        let _ = write!(out, "- **{}** ({}) — `{}`", p.name, p.kind, show(&p.root));
        match p.editor_running {
            Some(true) => out.push_str(" — editor running"),
            Some(false) => out.push_str(" — editor not running"),
            None => {}
        }
        out.push('\n');
    }
    out
}

fn parse_severity(s: &str) -> Option<Severity> {
    Some(match s.to_ascii_lowercase().as_str() {
        "info" => Severity::Info,
        "warning" => Severity::Warning,
        "error" => Severity::Error,
        "crash" => Severity::Crash,
        _ => return None,
    })
}

fn parse_source(s: &str) -> Option<ProblemSource> {
    Some(match s.to_ascii_lowercase().as_str() {
        "build" => ProblemSource::Build,
        "editor" => ProblemSource::Editor,
        "run" => ProblemSource::Run,
        _ => return None,
    })
}

fn severity_name(s: Severity) -> &'static str {
    match s {
        Severity::Info => "info",
        Severity::Warning => "warning",
        Severity::Error => "error",
        Severity::Crash => "crash",
    }
}

fn source_name(s: ProblemSource) -> &'static str {
    match s {
        ProblemSource::Build => "build",
        ProblemSource::Editor => "editor",
        ProblemSource::Run => "run",
    }
}

/// Detail lines shown per problem at most.
const MAX_DETAILS: usize = 30;

fn problems(ws: &dyn Workspace, args: &Value) -> Result<String, String> {
    let project = pick_project(ws, args)?;
    let source = opt_str(args, "source")?
        .map(|s| parse_source(s).ok_or(format!("Unknown source `{s}` (build, editor, run).")))
        .transpose()?;
    let min = opt_str(args, "min_severity")?
        .map(|s| {
            parse_severity(s).ok_or(format!(
                "Unknown severity `{s}` (info, warning, error, crash)."
            ))
        })
        .transpose()?;
    let mut list: Vec<Problem> = ws
        .problems(&project.root)
        .into_iter()
        .filter(|p| source.is_none_or(|s| p.source == s))
        .filter(|p| min.is_none_or(|m| p.diagnostic.severity >= m))
        .collect();
    if list.is_empty() {
        return Ok(format!("No problems in {}.", project.name));
    }
    list.sort_by(|a, b| {
        b.diagnostic
            .severity
            .cmp(&a.diagnostic.severity)
            .then(b.last_seen.cmp(&a.last_seen))
    });
    let mut out = format!("# Problems of {} ({})\n\n", project.name, list.len());
    for p in &list {
        let d = &p.diagnostic;
        let _ = write!(
            out,
            "- **{}** [{}]",
            severity_name(d.severity),
            source_name(p.source)
        );
        if let Some(c) = &d.code {
            let _ = write!(out, " `{c}`");
        }
        if let Some(c) = &d.category {
            let _ = write!(out, " {c}");
        }
        if let Some(l) = &d.location {
            let _ = write!(out, " {}", loc(&l.file, l.line));
        }
        let _ = write!(out, ": {}", d.message.trim());
        if p.count > 1 {
            let _ = write!(out, " (×{})", p.count);
        }
        out.push('\n');
        for a in &d.assets {
            let _ = writeln!(out, "  - asset `{a}`");
        }
        for line in d.details.iter().take(MAX_DETAILS) {
            let _ = writeln!(out, "      {}", line.trim_end());
        }
        if d.details.len() > MAX_DETAILS {
            let _ = writeln!(
                out,
                "      … {} more detail lines",
                d.details.len() - MAX_DETAILS
            );
        }
    }
    Ok(out)
}

/// The lines of a tail as a code block, keeping the most recent ones that
/// fit in the answer.
fn lines_block(header: String, lines: &[String]) -> String {
    let budget = MAX_CHARS.saturating_sub(header.len() + 200);
    let mut used = 0;
    let mut start = lines.len();
    while start > 0 {
        let n = lines[start - 1].chars().count() + 1;
        if used + n > budget {
            break;
        }
        used += n;
        start -= 1;
    }
    let mut out = header;
    if start > 0 {
        let _ = writeln!(
            out,
            "({start} earlier lines left out to fit the answer; ask for a smaller tail or filter.)\n"
        );
    }
    out.push_str("````text\n");
    for l in &lines[start..] {
        out.push_str(l);
        out.push('\n');
    }
    out.push_str("````\n");
    out
}

fn editor_log(ws: &dyn Workspace, args: &Value) -> Result<String, String> {
    let project = pick_project(ws, args)?;
    let tail = tail_arg(args)?;
    let min_level = opt_str(args, "min_level")?
        .map(|s| editor_log::parse_level(s).ok_or(format!("Unknown level `{s}`.")))
        .transpose()?;
    let query = LogQuery {
        tail,
        min_level,
        category: opt_str(args, "category")?.map(str::to_string),
        contains: opt_str(args, "contains")?.map(str::to_string),
    };
    let path = project.log_file.clone().ok_or(format!(
        "{} is not an Unreal project: it has no editor log.",
        project.name
    ))?;
    let found = match editor_log::read(&path, &query) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(format!(
                "No editor log yet at {} (the editor has not run).",
                show(&path)
            ));
        }
        Err(e) => return Err(format!("Cannot read {}: {e}", show(&path))),
    };
    if found.lines.is_empty() {
        return Ok(format!("No matching line in {}.", show(&path)));
    }
    let mut header = format!(
        "# Editor log of {} — last {} of {} matching lines\n`{}`",
        project.name,
        found.lines.len(),
        found.matched,
        show(&path)
    );
    if found.partial {
        let _ = write!(
            header,
            " (only the last {} MB of {} MB were read)",
            editor_log::SCAN_BYTES / (1024 * 1024),
            found.size / (1024 * 1024)
        );
    }
    header.push_str("\n\n");
    Ok(lines_block(header, &found.lines))
}

fn build_output(ws: &dyn Workspace, args: &Value) -> Result<String, String> {
    let project = pick_project(ws, args)?;
    let tail = tail_arg(args)?;
    let pane = match opt_str(args, "pane")? {
        None => OutputPane::Build,
        Some(p) if p.eq_ignore_ascii_case("build") => OutputPane::Build,
        Some(p) if p.eq_ignore_ascii_case("run") => OutputPane::Run,
        Some(p) => return Err(format!("Unknown pane `{p}` (build, run).")),
    };
    let what = if pane == OutputPane::Build {
        "build"
    } else {
        "run"
    };
    let lines = ws.output(&project.root, pane).unwrap_or_default();
    if lines.is_empty() {
        return Ok(format!(
            "No {what} output recorded for {} (output is recorded from the moment external agents are allowed).",
            project.name
        ));
    }
    let skip = lines.len().saturating_sub(tail);
    let header = format!(
        "# Last {what} output of {} ({} of {} lines)\n\n",
        project.name,
        lines.len() - skip,
        lines.len()
    );
    Ok(lines_block(header, &lines[skip..]))
}

fn find_definition(ws: &dyn Workspace, args: &Value) -> Result<String, String> {
    let name = req_str(args, "name")?;
    let project = pick_project(ws, args)?;
    let found = ws.find_definition(&project.root, name)?;
    if found.is_empty() {
        return Ok(format!(
            "`{name}` is not in the symbol index of {}.",
            project.name
        ));
    }
    let mut out = format!("# `{name}` in {}\n\n", project.name);
    for s in found.iter().take(MAX_RESULTS) {
        let _ = writeln!(
            out,
            "- {} — {} `{}`{}",
            loc(&s.path, s.line),
            s.kind,
            s.qualified_name,
            if s.is_definition {
                ""
            } else {
                " (declaration)"
            }
        );
    }
    if found.len() > MAX_RESULTS {
        let _ = writeln!(out, "… {} more", found.len() - MAX_RESULTS);
    }
    Ok(out)
}

fn who_includes(ws: &dyn Workspace, args: &Value) -> Result<String, String> {
    let file = req_str(args, "file")?;
    let project = pick_project(ws, args)?;
    let path = project_file(&project, file);
    let found = ws.who_includes(&project.root, &path)?;
    if found.is_empty() {
        return Ok(format!(
            "No file of {} includes {}.",
            project.name,
            show(&path)
        ));
    }
    let mut out = format!("# Files including {} ({})\n\n", show(&path), found.len());
    for i in &found {
        let _ = writeln!(out, "- {} — `{}`", loc(&i.path, i.line), i.include);
    }
    Ok(out)
}

fn outline(ws: &dyn Workspace, args: &Value) -> Result<String, String> {
    let file = req_str(args, "file")?;
    let project = pick_project(ws, args)?;
    let path = project_file(&project, file);
    let rows = ws.outline(&project.root, &path)?;
    if rows.is_empty() {
        return Ok(format!("No symbols indexed in {}.", show(&path)));
    }
    let mut out = format!("# Outline of {}\n\n", show(&path));
    for r in &rows {
        let _ = writeln!(
            out,
            "{}- {} {} — line {}{}",
            "  ".repeat(r.depth as usize),
            r.kind,
            r.label,
            r.line,
            if r.is_definition {
                ""
            } else {
                " (declaration)"
            }
        );
    }
    Ok(out)
}

fn semantic_search(ws: &dyn Workspace, args: &Value) -> Result<String, String> {
    let query = req_str(args, "query")?;
    let project = pick_project(ws, args)?;
    let hits = ws.semantic_search(&project.root, query)?;
    if hits.is_empty() {
        return Ok(format!("Nothing found in {} for “{query}”.", project.name));
    }
    let mut out = format!("# Semantic search in {}: “{query}”\n\n", project.name);
    for h in hits.iter().take(MAX_RESULTS) {
        let _ = writeln!(
            out,
            "- {} — {} `{}` (lines {}-{}, score {:.2})",
            loc(&h.path, h.line),
            h.kind,
            h.name,
            h.line,
            h.end_line,
            h.score
        );
        for l in h.excerpt.iter().take(4) {
            let _ = writeln!(out, "      {}", l.trim_end());
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;

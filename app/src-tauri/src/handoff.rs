//! Hand-off to an external agent, and "Copy context" (phase 4).
//!
//! The context of an explanation target (`explain::build`, same targets and
//! budget as the AI panel) is written as Markdown to
//! `%TEMP%\fennec\context-<id>.md`, then the agent of Settings > General >
//! "External agent" is opened in a new terminal at the project root with
//! the path of that file (`fennec_runner::terminal`). Fennec stops there:
//! it never reads, shows or waits for what the agent does. The files are
//! deleted when their project closes, and after 24 h at startup.

use crate::commands::{ExplainTarget, Sessions};
use crate::core::AppCore;
use crate::session::Session;
use fennec_ai::explain::{Context, ProjectCode, Target};
use fennec_settings::{AgentValues, agent_command};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};
use tauri::{State, WebviewWindow};

/// Context files older than this are deleted at startup.
pub const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

const PREFIX: &str = "context-";
const SUFFIX: &str = ".md";

/// `%TEMP%\fennec`.
pub fn context_dir() -> PathBuf {
    std::env::temp_dir().join("fennec")
}

/// What the header of a context file says.
pub struct Header<'a> {
    pub project: &'a str,
    pub root: &'a Path,
    pub engine_root: Option<&'a Path>,
    pub version: &'a str,
}

/// The kind of a target as one word (`symbol`, `selection`...).
fn kind_name(context: &Context) -> String {
    serde_json::to_value(context.kind)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default()
}

/// A code fence longer than any run of backticks in `text`, so the context
/// cannot close it early.
fn fence(text: &str) -> String {
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    "`".repeat((longest + 1).max(3))
}

/// The Markdown written for the agent and put on the clipboard by "Copy
/// context": a short header, then the context as the model would see it,
/// fenced.
pub fn context_markdown(header: &Header, context: &Context) -> String {
    let mut out = format!(
        "# Fennec context\n\n- Project: {} ({})\n- Target: {}: {}\n- Fennec {}\n",
        header.project,
        header.root.display(),
        kind_name(context),
        context.title,
        header.version,
    );
    out.push_str("- Paths are relative to the project root");
    if let Some(engine) = header.engine_root {
        out.push_str(&format!(", `Engine/...` paths to {}", engine.display()));
    }
    out.push_str("; lines are numbered.\n");
    if context.truncated {
        out.push_str("- The context was shortened to fit the limit.\n");
    }
    let fence = fence(&context.text);
    out.push_str(&format!(
        "\n{fence}text\n{}\n{fence}\n",
        context.text.trim_end()
    ));
    out
}

/// `context-<project hash>-<time>-<n>.md`: the project part lets its files
/// be deleted when it closes.
pub fn context_file_name(root: &Path, now_ms: u64, n: u64) -> String {
    format!(
        "{PREFIX}{}-{now_ms:x}-{n}{SUFFIX}",
        fennec_index::path_hash(root)
    )
}

fn is_context_file(name: &str) -> bool {
    name.starts_with(PREFIX) && name.ends_with(SUFFIX)
}

/// Writes `markdown` to a new context file of the project at `root`, in
/// `dir` (created if needed).
pub fn write_context(dir: &Path, root: &Path, markdown: &str) -> std::io::Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::fs::create_dir_all(dir)?;
    let name = context_file_name(
        root,
        crate::session::now_ms(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    );
    let path = dir.join(name);
    std::fs::write(&path, markdown)?;
    Ok(path)
}

/// Deletes the context files in `dir` that `remove` picks (by name and
/// metadata); returns how many went. Other files are never touched.
fn remove_files(dir: &Path, remove: impl Fn(&str, &std::fs::Metadata) -> bool) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_file() && is_context_file(&name) && remove(&name, &meta) {
            match std::fs::remove_file(entry.path()) {
                Ok(()) => removed += 1,
                Err(e) => log::warn!("cannot delete {}: {e}", entry.path().display()),
            }
        }
    }
    removed
}

/// The project at `root` closed: its context files go.
pub fn remove_project_files(dir: &Path, root: &Path) -> usize {
    let prefix = format!("{PREFIX}{}-", fennec_index::path_hash(root));
    remove_files(dir, |name, _| name.starts_with(&prefix))
}

/// Startup: context files last written more than `max_age` before `now`.
pub fn remove_old_files(dir: &Path, max_age: Duration, now: SystemTime) -> usize {
    remove_files(dir, |_, meta| {
        meta.modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .is_some_and(|age| age > max_age)
    })
}

/// A file of the project (relative to `root`, `/` or `\` separated) or of
/// the attached engine (`Engine/...`), absolute, when it exists. `..` and
/// absolute paths are refused.
fn absolute_file(root: &Path, engine_root: Option<&Path>, rel: &str) -> Option<PathBuf> {
    let rel = Path::new(rel);
    if !rel
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return None;
    }
    let join = |base: &Path| {
        rel.components()
            .fold(base.to_path_buf(), |p, c| p.join(c.as_os_str()))
    };
    std::iter::once(root)
        .chain(engine_root)
        .map(join)
        .find(|p| p.is_file())
}

/// Where an error is (its problem's location), for `{file}` and `{line}`.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ErrorLocation {
    pub file: PathBuf,
    pub line: u32,
}

/// `{file}` and `{line}` of a target: its file, absolute and existing, and
/// its line (a file starts at 1); an error has its problem's location, if
/// any.
fn file_and_line(
    root: &Path,
    engine_root: Option<&Path>,
    target: &Target,
    location: Option<&ErrorLocation>,
) -> (Option<PathBuf>, Option<u32>) {
    let (file, line) = match target {
        Target::Symbol { file, line } => (absolute_file(root, engine_root, file), Some(*line)),
        Target::File { file } => (absolute_file(root, engine_root, file), Some(1)),
        Target::Selection {
            file, start_line, ..
        } => (absolute_file(root, engine_root, file), Some(*start_line)),
        _ => match location {
            Some(l) => {
                let file = if l.file.is_absolute() {
                    Some(l.file.clone())
                } else {
                    absolute_file(root, engine_root, &l.file.to_string_lossy())
                };
                (file.filter(|f| f.is_file()), Some(l.line))
            }
            None => (None, None),
        },
    };
    // A line without its file means nothing to an agent.
    let line = line.filter(|_| file.is_some()).map(|l| l.max(1));
    (file, line)
}

/// What the window sends to the explanation backend, as `explain::build`
/// takes it.
/// A question is not handed off: its context needs semantic search, and no
/// hand-off entry point asks one.
fn to_target(target: ExplainTarget) -> Result<Target, String> {
    Ok(match target {
        ExplainTarget::Symbol { file, line } => Target::Symbol { file, line },
        ExplainTarget::File { file } => Target::File { file },
        ExplainTarget::Error { message } => Target::Error { message },
        ExplainTarget::Selection {
            file,
            start_line,
            end_line,
        } => Target::Selection {
            file,
            start_line,
            end_line,
        },
        ExplainTarget::Question { .. } => {
            return Err("a question cannot be handed off: ask it in the AI panel".into());
        }
    })
}

/// A target's context, ready to write.
struct Prepared {
    root: PathBuf,
    engine_root: Option<PathBuf>,
    target: Target,
    markdown: String,
}

fn prepare(session: &Session, target: ExplainTarget) -> Result<Prepared, String> {
    let root = session.project_root().ok_or("no project is open")?;
    let (Some(files), Some(index)) = (session.project_files(), session.index()) else {
        return Err("the project is not indexed".into());
    };
    let engine_root = index.engine().map(|e| e.root().to_path_buf());
    let target = to_target(target)?;
    let context = fennec_ai::explain::build(&ProjectCode::new(files, index), &target)
        .map_err(|e| e.to_string())?;
    let project = session
        .project()
        .map(|p| p.info().name.clone())
        .or_else(|| root.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let markdown = context_markdown(
        &Header {
            project: &project,
            root: &root,
            engine_root: engine_root.as_deref(),
            version: env!("CARGO_PKG_VERSION"),
        },
        &context,
    );
    Ok(Prepared {
        root,
        engine_root,
        target,
        markdown,
    })
}

/// "Copy context": the Markdown the agent would get, for the clipboard.
#[tauri::command]
pub fn agent_context(
    window: WebviewWindow,
    core: State<Arc<AppCore>>,
    sessions: State<Sessions>,
    target: ExplainTarget,
) -> Result<String, String> {
    let session = sessions.get(window.label(), &core);
    prepare(&session, target).map(|p| p.markdown)
}

/// What was opened, for the toast.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Handoff {
    /// The agent's program, by file name.
    pub agent: String,
    /// In Windows Terminal (else a new console window).
    pub windows_terminal: bool,
}

/// "Ask the external agent": writes the context file and opens the
/// configured agent on it in a new terminal at the project root.
#[tauri::command]
pub fn agent_handoff(
    window: WebviewWindow,
    core: State<Arc<AppCore>>,
    sessions: State<Sessions>,
    target: ExplainTarget,
    location: Option<ErrorLocation>,
) -> Result<Handoff, String> {
    let agent = core
        .settings
        .lock()
        .expect("settings")
        .general
        .external_agent
        .clone();
    if fennec_settings::agent_template(&agent).is_none() {
        return Err(fennec_settings::TemplateError::NotConfigured.to_string());
    }
    let session = sessions.get(window.label(), &core);
    let p = prepare(&session, target)?;
    let context_file = write_context(&context_dir(), &p.root, &p.markdown)
        .map_err(|e| format!("cannot write the context file: {e}"))?;
    let (file, line) = file_and_line(
        &p.root,
        p.engine_root.as_deref(),
        &p.target,
        location.as_ref(),
    );
    let values = AgentValues {
        context_file: &context_file,
        root: &p.root,
        file: file.as_deref(),
        line,
    };
    let launched = agent_command(&agent, &values)
        .map_err(|e| e.to_string())
        .and_then(|argv| {
            let launch = fennec_runner::terminal::open_in_terminal(&argv, &p.root)
                .map_err(|e| e.to_string())?;
            Ok((argv[0].clone(), launch))
        });
    match launched {
        Ok((program, launch)) => {
            let windows_terminal = !launch.new_console;
            log::info!(
                "hand-off: `{program}` opened in {}",
                if windows_terminal {
                    "Windows Terminal"
                } else {
                    "a new console"
                }
            );
            Ok(Handoff {
                agent: Path::new(&program)
                    .file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or(program),
                windows_terminal,
            })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&context_file);
            log::warn!("hand-off failed: {e}");
            Err(e)
        }
    }
}

#[cfg(test)]
#[path = "handoff_tests.rs"]
mod tests;

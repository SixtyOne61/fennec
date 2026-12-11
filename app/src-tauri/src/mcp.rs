//! Read-only MCP opening (ADR-0010): the `fennec mcp` subcommand, the named
//! pipe the app serves while "Allow external agents (MCP)" is on, and the
//! build/run output it records meanwhile for `build_output`.

use crate::commands::Sessions;
use crate::core::AppCore;
use crate::events::{Pane, UiEvent};
use crate::session::Session;
use fennec_mcp::pipe::Handler;
use fennec_mcp::tools::{
    IncludeLine, OutlineRow, OutputPane, ProjectView, SearchHit, SymbolLocation,
};
use fennec_mcp::{OutputRing, PipeServer, Workspace};
use fennec_unreal::UnrealProject;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};

/// `fennec mcp`: serves MCP on stdin/stdout and exits, before anything of
/// the app (Tauri, single instance, settings) is touched. `None` for any
/// other command line. Works in the GUI-subsystem release exe: an agent
/// spawning it passes redirected stdin/stdout handles, which it inherits.
pub fn run_from_args() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next()?;
    (first == "mcp" && args.next().is_none()).then(fennec_mcp::run_stdio)
}

/// The pipe served, while the setting is on.
static SERVER: Mutex<Option<PipeServer>> = Mutex::new(None);
/// Why the pipe could not be served, if it could not.
static ERROR: Mutex<Option<String>> = Mutex::new(None);
/// Build/run output is recorded (the pipe is served).
static RECORDING: AtomicBool = AtomicBool::new(false);

/// Starts or stops serving after the setting changed (and at startup).
pub fn sync(app: &AppHandle) {
    let on = app
        .state::<Arc<AppCore>>()
        .settings
        .lock()
        .expect("settings")
        .general
        .mcp;
    let mut server = SERVER.lock().expect("mcp server");
    let handle = app.clone();
    let result = apply(&mut server, on, &fennec_mcp::pipe_name(), move || {
        Arc::new(move |tool: &str, args: &serde_json::Value| {
            fennec_mcp::execute(&AppWorkspace(&handle), tool, args)
        })
    });
    if let Err(e) = &result {
        log::warn!("mcp: {e}");
    }
    *ERROR.lock().expect("mcp error") = result.err();
    RECORDING.store(server.is_some(), Ordering::Relaxed);
    if server.is_none() {
        // Off: the recorded output goes with it.
        for s in app.state::<Sessions>().all() {
            s.bus.output.release();
        }
    }
}

/// Brings `slot` in line with `on`. Turning on twice keeps the server.
fn apply(
    slot: &mut Option<PipeServer>,
    on: bool,
    name: &str,
    handler: impl FnOnce() -> Arc<Handler>,
) -> Result<(), String> {
    if !on {
        // Dropping it stops serving: the next call finds no pipe.
        *slot = None;
        return Ok(());
    }
    if slot.is_none() {
        let server = PipeServer::start(name, handler())
            .map_err(|e| format!("cannot serve the MCP pipe {name}: {e}"))?;
        *slot = Some(server);
    }
    Ok(())
}

/// For the Settings help text.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct McpInfo {
    /// The command registering Fennec in Claude Code.
    command: String,
    serving: bool,
    error: Option<String>,
}

#[tauri::command]
pub fn mcp_info() -> McpInfo {
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "fennec.exe".into());
    McpInfo {
        command: format!("claude mcp add fennec -- \"{exe}\" mcp"),
        serving: SERVER.lock().expect("mcp server").is_some(),
        error: ERROR.lock().expect("mcp error").clone(),
    }
}

// ------------------------------------------------------------- recording

#[derive(Default)]
struct Rings {
    build: OutputRing,
    run: OutputRing,
}

impl Rings {
    fn pane(&mut self, pane: Pane) -> Option<&mut OutputRing> {
        match pane {
            Pane::Build => Some(&mut self.build),
            Pane::Run => Some(&mut self.run),
            Pane::Editor | Pane::Debug => None,
        }
    }
}

/// The last build and run lines of a window, for `build_output`. Allocated
/// on the first line seen while the pipe is served, freed when it stops.
#[derive(Clone, Default)]
pub struct OutputTap(Arc<Mutex<Option<Rings>>>);

impl OutputTap {
    /// Called for every event of the window's bus.
    pub fn observe(&self, e: &UiEvent) {
        if !RECORDING.load(Ordering::Relaxed) {
            return;
        }
        self.record(e);
    }

    fn record(&self, e: &UiEvent) {
        let mut rings = self.0.lock().expect("output tap");
        match e {
            UiEvent::Lines { pane, lines } => {
                if let Some(ring) = rings.get_or_insert_with(Rings::default).pane(*pane) {
                    for l in lines {
                        ring.push(l.t.clone());
                    }
                }
            }
            UiEvent::ClearPane { pane } => {
                if let Some(ring) = rings.as_mut().and_then(|r| r.pane(*pane)) {
                    ring.clear();
                }
            }
            _ => {}
        }
    }

    fn lines(&self, pane: Pane) -> Option<Vec<String>> {
        let mut rings = self.0.lock().expect("output tap");
        let ring = rings.as_mut()?.pane(pane)?;
        Some(ring.tail(ring.len()))
    }

    pub fn release(&self) {
        *self.0.lock().expect("output tap") = None;
    }
}

// ------------------------------------------------------------- workspace

/// The open windows, as the tools see them.
struct AppWorkspace<'a>(&'a AppHandle);

fn norm(p: &Path) -> String {
    p.to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

impl AppWorkspace<'_> {
    fn session(&self, root: &Path) -> Result<Arc<Session>, String> {
        let wanted = norm(root);
        self.0
            .state::<Sessions>()
            .all()
            .into_iter()
            .find(|s| s.project_root().is_some_and(|r| norm(&r) == wanted))
            .ok_or_else(|| format!("{} is no longer open in Fennec.", root.display()))
    }
}

const INDEX_OFF: &str = "The code index is off for this project (Settings > Modules > Code index).";

impl Workspace for AppWorkspace<'_> {
    fn projects(&self) -> Vec<ProjectView> {
        let mut out: Vec<ProjectView> = self
            .0
            .state::<Sessions>()
            .all()
            .iter()
            .filter_map(|s| {
                let root = s.project_root()?;
                let Some(project) = s.project() else {
                    let name = root
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| root.display().to_string());
                    return Some(ProjectView {
                        name,
                        root,
                        kind: "folder".into(),
                        editor_running: None,
                        log_file: None,
                    });
                };
                let info = project.info();
                let unreal = project.as_any().downcast_ref::<UnrealProject>();
                Some(ProjectView {
                    name: info.name.clone(),
                    root,
                    kind: info.provider.to_string(),
                    editor_running: unreal.and_then(UnrealProject::editor_running),
                    log_file: unreal.map(UnrealProject::log_file),
                })
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    fn problems(&self, root: &Path) -> Vec<fennec_diagnostics::Problem> {
        self.session(root).map(|s| s.problems()).unwrap_or_default()
    }

    fn output(&self, root: &Path, pane: OutputPane) -> Option<Vec<String>> {
        let pane = match pane {
            OutputPane::Build => Pane::Build,
            OutputPane::Run => Pane::Run,
        };
        self.session(root).ok()?.bus.output.lines(pane)
    }

    fn find_definition(&self, root: &Path, name: &str) -> Result<Vec<SymbolLocation>, String> {
        let s = self.session(root)?;
        let (qualifier, short) = name
            .rsplit_once("::")
            .or_else(|| name.rsplit_once('.'))
            .unwrap_or(("", name));
        let found = s
            .index_definitions(Path::new(""), short, qualifier)
            .ok_or(INDEX_OFF)?;
        let (project, engine) = s.index_roots().ok_or(INDEX_OFF)?;
        Ok(found
            .candidates
            .into_iter()
            .map(|h| {
                let base = if h.engine {
                    engine.as_ref()
                } else {
                    Some(&project)
                };
                SymbolLocation {
                    path: base.map_or_else(|| PathBuf::from(&h.file), |b| b.join(&h.file)),
                    line: h.symbol.line,
                    kind: h.symbol.kind.as_str().to_string(),
                    qualified_name: h.symbol.qualified_name,
                    is_definition: h.symbol.is_definition,
                }
            })
            .collect())
    }

    fn who_includes(&self, root: &Path, file: &Path) -> Result<Vec<IncludeLine>, String> {
        let s = self.session(root)?;
        s.index().ok_or(INDEX_OFF)?;
        let found = s
            .index_who_includes(file)
            .ok_or_else(|| format!("{} is not a file of the project.", file.display()))?;
        Ok(found
            .into_iter()
            .map(|r| IncludeLine {
                path: root.join(&r.file),
                line: r.line,
                include: r.include,
            })
            .collect())
    }

    fn outline(&self, root: &Path, file: &Path) -> Result<Vec<OutlineRow>, String> {
        let s = self.session(root)?;
        s.index().ok_or(INDEX_OFF)?;
        let rows = s.index_outline(file).ok_or_else(|| {
            format!(
                "{} is neither a file of the project nor an indexed engine header.",
                file.display()
            )
        })?;
        Ok(rows
            .into_iter()
            .map(|e| OutlineRow {
                label: e.label,
                kind: e.symbol.kind.as_str().to_string(),
                line: e.symbol.line,
                depth: e.depth,
                is_definition: e.symbol.is_definition,
            })
            .collect())
    }

    fn semantic_search(&self, root: &Path, query: &str) -> Result<Vec<SearchHit>, String> {
        let s = self.session(root)?;
        let pipeline = s.semantic().ok_or(
            "Semantic search is off for this project (Settings > Modules > Local AI, with the code index on).",
        )?;
        if !pipeline.status().prepared {
            return Err("Semantic search is not prepared for this project: in Fennec, open the Search view and click \"Prepare semantic search\".".into());
        }
        // Loads the embedding model if needed, as the Search view does.
        let hits = pipeline.search(query).map_err(|e| e.to_string())?;
        Ok(hits
            .into_iter()
            .map(|h| SearchHit {
                path: root.join(&h.file),
                line: h.line,
                end_line: h.end_line,
                name: h.name,
                kind: h.kind,
                score: h.score,
                excerpt: h.excerpt,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Line;
    use fennec_mcp::ToolOutcome;
    use serde_json::json;

    fn unique_name(tag: &str) -> String {
        format!(r"\\.\pipe\fennec-mcp-app-test-{tag}-{}", std::process::id())
    }

    fn handler() -> Arc<Handler> {
        Arc::new(|tool: &str, _: &serde_json::Value| ToolOutcome::ok(tool))
    }

    #[test]
    fn the_pipe_follows_the_setting() {
        let name = unique_name("setting");
        let caller = fennec_mcp::PipeCaller::new(name.clone());
        use fennec_mcp::ToolCaller;
        let mut slot = None;

        // Off (the default): nothing listens, the call is refused.
        apply(&mut slot, false, &name, handler).unwrap();
        assert!(slot.is_none());
        let out = caller.call("problems", &json!({}));
        assert!(out.is_error);
        assert_eq!(out.text, fennec_mcp::pipe::NOT_RUNNING);

        apply(&mut slot, true, &name, handler).unwrap();
        assert_eq!(
            caller.call("problems", &json!({})),
            ToolOutcome::ok("problems")
        );
        // On again: the same server stays.
        apply(&mut slot, true, &name, || panic!("not restarted")).unwrap();

        apply(&mut slot, false, &name, handler).unwrap();
        assert!(caller.call("problems", &json!({})).is_error);
    }

    #[test]
    fn the_tap_records_build_and_run_panes_only_while_on() {
        let tap = OutputTap::default();
        let lines = |pane, t: &str| UiEvent::Lines {
            pane,
            lines: vec![Line::new(t, 'l')],
        };
        // `observe` is gated by RECORDING; `record` is what it does when on.
        tap.record(&lines(Pane::Build, "> UnrealBuildTool"));
        tap.record(&lines(Pane::Build, "error C2065"));
        tap.record(&lines(Pane::Editor, "LogTemp: hello"));
        tap.record(&lines(Pane::Run, "> Game.exe"));
        assert_eq!(
            tap.lines(Pane::Build).unwrap(),
            ["> UnrealBuildTool", "error C2065"]
        );
        assert_eq!(tap.lines(Pane::Run).unwrap(), ["> Game.exe"]);
        assert!(tap.lines(Pane::Editor).is_none());
        tap.record(&UiEvent::ClearPane { pane: Pane::Build });
        assert!(tap.lines(Pane::Build).unwrap().is_empty());
        tap.release();
        assert!(tap.lines(Pane::Run).is_none());

        // Off: nothing is allocated.
        let off = OutputTap::default();
        if !RECORDING.load(Ordering::Relaxed) {
            off.observe(&lines(Pane::Build, "x"));
            assert!(off.0.lock().unwrap().is_none());
        }
    }
}

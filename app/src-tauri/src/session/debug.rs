//! Debug part of a session (module `debug`, ADR-0012): the debug session
//! (none / starting / running / paused / ending), the debug host that runs
//! it and the breakpoints of the window.
//!
//! The host is `fennec.exe debug-host`, started by `fennec-runner` in its
//! own job for the session only and driven over DAP
//! (`fennec_debug::client`). Requests wait for their answer, so they are
//! sent from threads of their own, never under this part's lock; the
//! host's events come on the client's reader thread.
//!
//! A session ends in one place, [`Session::on_host_exit`]: Stop, a host
//! error or the debuggee's end only make the host quit (`disconnect`, then
//! its stdin closed, then killed if it lingers). A launched debuggee is in
//! the host's job and dies with it; an attached one is detached by the
//! host, or by Windows when the host dies, and keeps running.
//!
//! The breakpoints are saved in the project state at each change (relative
//! to the project root, or `Engine/...`) and loaded when an Unreal project
//! opens with the module on, or when the module is turned on.

use super::{Session, run_changed};
use crate::events::{Line, Pane, UiEvent};
use fennec_core::{CommandSpec, RunMode};
use fennec_debug::adapter::{Adapter, host_command};
use fennec_debug::attach::{self, AttachError, ProcessInfo};
use fennec_debug::breakpoints::{self, Breakpoints};
use fennec_debug::client::{Client, ClientError, Incoming};
use fennec_debug::session::{HostEvent, Phase, Step, output_lines};
use fennec_debug::values::{self, Unavailable};
use fennec_runner::ProcessHandle;
use fennec_unreal::UnrealProject;
use fennec_unreal::engine::{EngineInstall, EngineKind};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long the host may take to quit after `disconnect` and the end of its
/// stdin before it is killed.
const QUIT_GRACE: Duration = Duration::from_secs(5);

/// Frames read at a stop (the location, the first page of the call stack)
/// and by each "Load more": each one looked up can load a module's symbols.
const STACK_PAGE: u32 = fennec_debug::stack::PAGE;

/// A process "Attach to process…" offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DebugProcess {
    pub pid: u32,
    /// The executable's name (`UnrealEditor.exe`).
    pub name: String,
    /// The executable's full path, when it can be read.
    pub path: Option<String>,
    /// Its main window's title, if it has one.
    pub title: Option<String>,
    /// An Unreal editor (`UnrealEditor*.exe`).
    pub editor: bool,
    /// It loaded the project's code (a module from its `Binaries`).
    pub project: bool,
}

impl From<ProcessInfo> for DebugProcess {
    fn from(p: ProcessInfo) -> Self {
        DebugProcess {
            editor: p.is_editor(),
            pid: p.pid,
            path: p.path.map(|p| p.display().to_string()),
            title: p.title,
            project: p.loads_project,
            name: p.name,
        }
    }
}

/// Why the start of a session failed, for the console and the toast: a
/// denied attach (an elevated process, another user's) says how to do it.
fn start_failure(command: &str, error: &ClientError) -> (String, bool) {
    match error {
        ClientError::Failed(message) if command == "attach" => {
            match AttachError::from_message(message) {
                AttachError::AccessDenied => (
                    format!(
                        "access denied: run Fennec as administrator to debug this process ({message})"
                    ),
                    true,
                ),
                AttachError::Other(m) => (m, false),
            }
        }
        _ => (error.to_string(), false),
    }
}

/// The `disconnect` that ends a session: it kills only a launched
/// debuggee. An attached one is detached from (the host also refuses to
/// kill it).
fn disconnect_arguments(launched: bool) -> Value {
    json!({"terminateDebuggee": launched})
}

/// What a debug session debugs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum DebugTarget {
    /// A process started under the debugger (killed by Stop).
    Launch {
        program: PathBuf,
        args: Vec<String>,
        cwd: PathBuf,
        env: Vec<(String, String)>,
    },
    /// A running process (detached from by Stop, never killed).
    #[serde(rename_all = "camelCase")]
    Attach { process_id: u32 },
}

/// [`Phase`] for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum DebugPhase {
    None,
    Starting,
    Running,
    Paused,
    Ending,
}

impl From<Phase> for DebugPhase {
    fn from(p: Phase) -> Self {
        match p {
            Phase::None => DebugPhase::None,
            Phase::Starting => DebugPhase::Starting,
            Phase::Running => DebugPhase::Running,
            Phase::Paused => DebugPhase::Paused,
            Phase::Ending => DebugPhase::Ending,
        }
    }
}

/// Where the viewer shows a stop: the first frame of the stopped thread
/// with a source file on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DebugLocation {
    pub path: String,
    /// From 1.
    pub line: u32,
    /// Position of its frame in the stack (0: the top).
    pub frame: u32,
}

/// Where a frame's code comes from: the Debug panel can fold the frames
/// that are not the project's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum DebugFrameOrigin {
    Project,
    Engine,
    /// No source file on this machine (Windows, the CRT, no symbols).
    Other,
}

/// One frame of the call stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DebugFrame {
    /// The host's frame id, valid until the debuggee goes on.
    pub id: i64,
    /// Without its module; `image+0xoffset` without symbols.
    pub function: String,
    /// The module's image (`UnrealEditor-Engine.dll`), when known.
    pub module: Option<String>,
    /// The source file on this machine (it can be opened).
    pub path: Option<String>,
    /// The source file as the PDB has it, when it is not on this machine.
    pub pdb_path: Option<String>,
    /// From 1; 0 without a source line.
    pub line: u32,
    pub origin: DebugFrameOrigin,
}

/// A page of the call stack of the stopped thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DebugStack {
    /// The stop it belongs to (`DebugStopped.stop`).
    pub stop: u64,
    /// Position of the first frame (0: the top).
    pub start: u32,
    pub frames: Vec<DebugFrame>,
    /// Frames of the whole stack.
    pub total: u32,
}

/// Why a value cannot be shown (the Debug panel names it, never as an
/// error).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum DebugUnavailable {
    OptimizedAway,
    UnreadableMemory,
    Other,
}

impl From<Unavailable> for DebugUnavailable {
    fn from(u: Unavailable) -> Self {
        match u {
            Unavailable::OptimizedAway => DebugUnavailable::OptimizedAway,
            Unavailable::UnreadableMemory => DebugUnavailable::UnreadableMemory,
            Unavailable::Other => DebugUnavailable::Other,
        }
    }
}

/// A local, a field or an item, as natvis shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DebugVariable {
    pub name: String,
    /// At most 1,000 characters ("…" marks a cut).
    pub value: String,
    pub type_name: String,
    /// The host's reference to its children (0: none), valid until the
    /// debuggee goes on.
    pub reference: i64,
    pub unavailable: Option<DebugUnavailable>,
}

/// A page of children (of a frame's locals, or of a value).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DebugVariables {
    /// The stop it belongs to (`DebugStopped.stop`).
    pub stop: u64,
    /// The reference whose children these are (for the locals, their
    /// scope's).
    pub reference: i64,
    /// Position of the first one.
    pub start: u32,
    pub variables: Vec<DebugVariable>,
    /// More follow (read with `start` + the number read).
    pub more: bool,
}

/// A `variables` answer for the UI.
fn variables_view(stop: u64, reference: i64, start: u32, body: &Value) -> DebugVariables {
    let (list, more) = fennec_debug::values::variables(body);
    DebugVariables {
        stop,
        reference,
        start,
        variables: list
            .into_iter()
            .map(|v| DebugVariable {
                name: v.name,
                value: v.value,
                type_name: v.type_name,
                reference: v.reference,
                unavailable: v.unavailable.map(Into::into),
            })
            .collect(),
        more,
    }
}

/// The frames of a `stackTrace` answer for the UI.
fn stack_view(
    body: &Value,
    root: &Path,
    engine: Option<&Path>,
    exists: &impl Fn(&Path) -> bool,
) -> (Vec<DebugFrame>, u32) {
    use fennec_debug::stack::Origin;
    let (frames, total) = fennec_debug::stack::frames(body, root, engine, exists);
    let frames = frames
        .into_iter()
        .map(|f| DebugFrame {
            id: f.id,
            function: f.function,
            module: f.module,
            path: f.path.map(|p| p.display().to_string()),
            pdb_path: f.pdb_path,
            line: f.line,
            origin: match f.origin {
                Origin::Project => DebugFrameOrigin::Project,
                Origin::Engine => DebugFrameOrigin::Engine,
                Origin::Other => DebugFrameOrigin::Other,
            },
        })
        .collect();
    (frames, u32::try_from(total).unwrap_or(u32::MAX))
}

/// Step over (F10), into (F11), out (Shift+F11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum DebugStepKind {
    Over,
    Into,
    Out,
}

impl DebugStepKind {
    fn command(self) -> &'static str {
        match self {
            DebugStepKind::Over => "next",
            DebugStepKind::Into => "stepIn",
            DebugStepKind::Out => "stepOut",
        }
    }
}

/// Where the engine of a project comes from, for the "no engine symbols"
/// notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum DebugEngineKind {
    /// The launcher can add the symbols (an install option).
    Launcher,
    /// Built from source, or an installed build made without symbols.
    Source,
    CustomInstalled,
}

impl From<EngineKind> for DebugEngineKind {
    fn from(k: EngineKind) -> Self {
        match k {
            EngineKind::Launcher => DebugEngineKind::Launcher,
            EngineKind::Source => DebugEngineKind::Source,
            EngineKind::CustomInstalled => DebugEngineKind::CustomInstalled,
        }
    }
}

/// The debug session of the editor of `spec`, the command Play runs: same
/// program, arguments (remote execution included), environment and folder.
fn launch_target(spec: &CommandSpec) -> DebugTarget {
    DebugTarget::Launch {
        program: spec.program.clone(),
        args: spec.args.clone(),
        cwd: spec.cwd.clone(),
        env: spec.env.clone(),
    }
}

/// What to tell about the engine's symbols before a launch: `None` when it
/// has them or the notice is off for this build (`off`, the saved list).
fn symbols_notice(engine: &EngineInstall, off: &str) -> Option<(String, DebugEngineKind)> {
    if engine.has_symbols() {
        return None;
    }
    let key = engine.build_key();
    if fennec_debug::module::symbols_notice_off(off, &key) {
        return None;
    }
    Some((key, engine.kind().into()))
}

/// One breakpoint of a file, for the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DebugBreakpoint {
    /// The line it was set on.
    pub line: u32,
    /// Bound in a loaded module of the debuggee.
    pub verified: bool,
    /// Where it is bound (the next line with code), when bound.
    pub bound_line: Option<u32>,
    /// Why it is not bound, as the host said.
    pub message: Option<String>,
}

/// The breakpoints of one file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DebugFileBreakpoints {
    pub path: String,
    pub breakpoints: Vec<DebugBreakpoint>,
}

/// The debug state of a window, read by the module's frontend when it loads.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DebugStatus {
    pub phase: DebugPhase,
    /// The session attached to a process (Stop detaches).
    pub attached: bool,
    pub files: Vec<DebugFileBreakpoints>,
    /// Folders whose C++ files take breakpoints: the project root and the
    /// engine's `Engine` folder (empty when the project is not Unreal).
    pub breakpoint_roots: Vec<PathBuf>,
}

/// A `stopped` event, until its location is known.
struct Stopped {
    thread_id: i64,
    reason: String,
    description: Option<String>,
    text: Option<String>,
}

/// The host of a session and its client.
#[derive(Clone)]
struct Live {
    client: Client,
    host: ProcessHandle,
}

#[derive(Default)]
pub(super) struct DebugPart {
    state: Mutex<DebugState>,
    /// Held while the breakpoints are saved, so the last change is written
    /// last.
    saving: Mutex<()>,
}

#[derive(Default)]
struct DebugState {
    phase: Phase,
    /// Counts sessions: callbacks of an earlier one are ignored.
    generation: u64,
    /// While the host runs.
    live: Option<Live>,
    /// Launched (Stop kills it) rather than attached (Stop detaches).
    launched: bool,
    exit_code: Option<i64>,
    /// The debuggee's process id, once the host told it.
    pid: Option<u32>,
    /// The "no engine symbols" notice was shown for this project.
    symbols_notice_shown: bool,
    /// Why the session is ending, when it is a failure.
    error: Option<String>,
    /// The failure is a denied attach.
    access_denied: bool,
    /// The thread of the current stop, while paused.
    thread: Option<i64>,
    /// Counts stops and resumes: a stop is told to the UI only if the
    /// debuggee has not gone on meanwhile.
    stop_seq: u64,
    breakpoints: Breakpoints,
}

impl DebugPart {
    fn st(&self) -> MutexGuard<'_, DebugState> {
        self.state.lock().expect("debug state")
    }
}

fn file_view(b: &Breakpoints, path: &str) -> DebugFileBreakpoints {
    DebugFileBreakpoints {
        path: path.to_string(),
        breakpoints: b
            .of(path)
            .iter()
            .map(|bp| DebugBreakpoint {
                line: bp.line,
                verified: bp.verified,
                bound_line: bp.bound_line,
                message: bp.message.clone(),
            })
            .collect(),
    }
}

/// Level of a console line for an `output` category.
fn output_level(category: &str) -> char {
    match category {
        "stderr" | "important" => 'w',
        "telemetry" => 'v',
        _ => 'l',
    }
}

/// The `launch` / `attach` request of `target`.
fn start_request(
    target: &DebugTarget,
    options: &fennec_debug::DebugOptions,
    natvis: &[PathBuf],
) -> (&'static str, Value) {
    let ms_symbol_server = options.ms_symbol_server;
    let stop_on_ensure = options.stop_on_ensure;
    match target {
        DebugTarget::Launch {
            program,
            args,
            cwd,
            env,
        } => {
            let env: Map<String, Value> = env
                .iter()
                .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                .collect();
            (
                "launch",
                json!({
                    "program": program,
                    "args": args,
                    "cwd": cwd,
                    "env": env,
                    "msSymbolServer": ms_symbol_server,
                    "stopOnEnsure": stop_on_ensure,
                    "natvis": natvis,
                }),
            )
        }
        DebugTarget::Attach { process_id } => (
            "attach",
            json!({"processId": process_id, "msSymbolServer": ms_symbol_server,
                   "stopOnEnsure": stop_on_ensure, "natvis": natvis}),
        ),
    }
}

/// Makes the host quit: `disconnect` (kill a launched debuggee, detach an
/// attached one), the end of its stdin, then a kill if it is still there.
fn quit_host(live: Live, terminate: bool) {
    let spawned = std::thread::Builder::new()
        .name("debug-quit".into())
        .spawn(move || {
            if let Err(e) = live
                .client
                .call("disconnect", disconnect_arguments(terminate))
            {
                log::info!("debug: disconnect: {e}");
            }
            live.client.close_input();
            let deadline = Instant::now() + QUIT_GRACE;
            while live.host.is_running() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(50));
            }
            if live.host.is_running() {
                log::warn!("debug: the host did not quit, killing it");
                live.host.kill();
            }
        });
    if let Err(e) = spawned {
        log::error!("debug: cannot end the host: {e}");
    }
}

impl Session {
    pub(super) fn debug_enabled(&self) -> bool {
        self.core
            .registry
            .lock()
            .expect("registry")
            .is_enabled(fennec_debug::MODULE_ID)
    }

    fn debug_options(&self) -> fennec_debug::DebugOptions {
        self.core
            .registry
            .lock()
            .expect("registry")
            .settings(fennec_debug::MODULE_ID)
            .map(fennec_debug::options_from)
            .unwrap_or_default()
    }

    /// A debug session exists (from its start until its host has ended).
    pub(super) fn debug_active(&self) -> bool {
        self.debug.st().phase.is_active()
    }

    /// The debuggee is frozen in the debugger: the editor monitor and
    /// remote execution leave it alone.
    pub(super) fn debug_paused(&self) -> bool {
        self.debug.st().phase == Phase::Paused
    }

    /// A session runs on a process Fennec launched (the editor of Debug).
    pub(super) fn debug_launched(&self) -> bool {
        let s = self.debug.st();
        s.phase.is_active() && s.launched
    }

    /// The process of the session, once known.
    pub(super) fn debug_pid(&self) -> Option<u32> {
        let s = self.debug.st();
        s.pid.filter(|_| s.phase.is_active())
    }

    /// After Debug's build: the editor, as Play would start it, under the
    /// debug host. The log tail, Problems and Live Coding follow it as for
    /// Play.
    pub(super) fn debug_launch(self: &Arc<Self>) -> Result<(), String> {
        let spec = self.run_spec(RunMode::Editor)?;
        self.check_engine_symbols();
        self.follow_run_log(&spec);
        self.debug_start(launch_target(&spec))
    }

    /// "Attach to process…": the processes of the user, those that loaded
    /// the project's code and the editors first. Reads every process's
    /// modules: call it off the main thread.
    pub fn debug_processes(&self) -> Result<Vec<DebugProcess>, String> {
        if !self.debug_enabled() {
            return Err("the debug module is off".into());
        }
        let (root, _) = self
            .breakpoint_bases()
            .ok_or("debugging is available for Unreal projects")?;
        let mut list = attach::processes(&root);
        attach::order(&mut list);
        Ok(list.into_iter().map(Into::into).collect())
    }

    /// Attaches to the process `pid`: a session like a launched one, but
    /// Stop detaches (the process is never killed). An editor of a known
    /// engine without PDB files gets the engine symbols notice.
    pub fn debug_attach(self: &Arc<Self>, pid: u32) -> Result<(), String> {
        if self.debug_active() {
            self.bus.notice("notice.debugBusy", None, None);
            return Ok(());
        }
        if let Some(engine) = self.engine_of_process(pid) {
            self.check_symbols_of(&engine);
        }
        self.debug_start(DebugTarget::Attach { process_id: pid })
    }

    /// The engine of `pid` when it is an Unreal editor of the project's
    /// engine or of a registered one.
    fn engine_of_process(&self, pid: u32) -> Option<EngineInstall> {
        let exe = attach::executable(pid)?;
        let name = exe.file_name()?.to_string_lossy().into_owned();
        let info = ProcessInfo {
            pid,
            name,
            path: None,
            title: None,
            loads_project: false,
        };
        if !info.is_editor() {
            return None;
        }
        let project = self.unreal()?;
        let ue_project = project.as_any().downcast_ref::<UnrealProject>()?;
        let mut known = vec![(
            ue_project.engine.association.clone(),
            ue_project.engine.root.clone(),
        )];
        known.extend(fennec_unreal::engine::registered_engines());
        fennec_unreal::engine::engine_of_executable(&exe, &known)
    }

    /// The engine has no PDB files: tells it once per project, unless it
    /// was turned off for this engine build. The session starts anyway.
    fn check_engine_symbols(&self) {
        let Some(project) = self.unreal() else {
            return;
        };
        let Some(ue_project) = project.as_any().downcast_ref::<UnrealProject>() else {
            return;
        };
        self.check_symbols_of(&ue_project.engine);
    }

    /// The symbols notice for `engine` (the project's, or the one of the
    /// editor attached to).
    fn check_symbols_of(&self, engine: &EngineInstall) {
        let off = self
            .core
            .module_value(
                fennec_debug::MODULE_ID,
                fennec_debug::settings::SYMBOLS_NOTICE_OFF,
            )
            .as_str()
            .unwrap_or_default()
            .to_string();
        let Some((engine, kind)) = symbols_notice(engine, &off) else {
            return;
        };
        let first = !std::mem::replace(&mut self.debug.st().symbols_notice_shown, true);
        if first {
            log::info!("debug: the engine has no symbols ({engine})");
            self.bus.send(UiEvent::DebugSymbolsMissing { engine, kind });
        }
    }

    /// "Don't show again for this engine": `engine` is the build key the
    /// notice carried.
    pub fn debug_symbols_notice_off(&self, engine: &str) -> Result<(), String> {
        {
            let mut registry = self.core.registry.lock().expect("registry");
            let off = registry
                .settings(fennec_debug::MODULE_ID)
                .and_then(|s| s.get(fennec_debug::settings::SYMBOLS_NOTICE_OFF))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let off = fennec_debug::module::with_symbols_notice_off(&off, engine);
            registry
                .set_setting(
                    fennec_debug::MODULE_ID,
                    fennec_debug::settings::SYMBOLS_NOTICE_OFF,
                    Value::String(off),
                )
                .map_err(|e| e.to_string())?;
        }
        self.core.persist_modules();
        Ok(())
    }

    /// The `.natvis` files of a session: the engine's `Unreal.natvis`, the
    /// project's own, then the `extra_natvis` setting.
    fn natvis_files(&self, options: &fennec_debug::DebugOptions) -> Vec<PathBuf> {
        match self.breakpoint_bases() {
            Some((root, engine)) => {
                values::natvis_files(&root, engine.as_deref(), &options.extra_natvis)
            }
            None => options.extra_natvis.clone(),
        }
    }

    /// The project root and the engine root, for an Unreal project.
    fn breakpoint_bases(&self) -> Option<(PathBuf, Option<PathBuf>)> {
        let root = self.unreal()?.info().root.clone();
        Some((root, self.engine_root()))
    }

    pub fn debug_status(&self) -> DebugStatus {
        let breakpoint_roots = self
            .breakpoint_bases()
            .map(|(root, engine)| {
                std::iter::once(root)
                    .chain(engine.map(|e| e.join("Engine")))
                    .collect()
            })
            .unwrap_or_default();
        let s = self.debug.st();
        DebugStatus {
            breakpoint_roots,
            phase: s.phase.into(),
            attached: s.phase.is_active() && !s.launched,
            files: s
                .breakpoints
                .files()
                .iter()
                .map(|f| file_view(&s.breakpoints, f))
                .collect(),
        }
    }

    fn send_debug_state(&self) {
        let (phase, attached) = {
            let s = self.debug.st();
            (s.phase, s.phase.is_active() && !s.launched)
        };
        self.bus.send(UiEvent::DebugState {
            phase: phase.into(),
            attached,
        });
    }

    fn send_breakpoints(&self, path: &str) {
        let view = file_view(&self.debug.st().breakpoints, path);
        self.bus.send(UiEvent::DebugBreakpoints { file: view });
    }

    /// Applies `step` to the session `generation`, if it is still the
    /// current one and the step applies; tells the UI. True when it did.
    fn debug_step(&self, generation: u64, step: Step) -> bool {
        let changed = {
            let mut s = self.debug.st();
            match s.phase.next(step) {
                Some(next) if s.generation == generation => {
                    s.phase = next;
                    true
                }
                _ => false,
            }
        };
        if changed {
            self.send_debug_state();
        }
        changed
    }

    // --------------------------------------------------------------- start

    /// Starts a debug session: the host, then `launch` or `attach`, the
    /// breakpoints, `configurationDone`. Returns once the session is
    /// starting; the rest follows as events.
    pub fn debug_start(self: &Arc<Self>, target: DebugTarget) -> Result<(), String> {
        if !self.debug_enabled() {
            return Err("the debug module is off".into());
        }
        if self.unreal().is_none() {
            return Err("debugging is available for Unreal projects".into());
        }
        let generation = {
            let mut s = self.debug.st();
            let next = s
                .phase
                .next(Step::Start)
                .ok_or("a debug session is already running")?;
            s.phase = next;
            s.generation += 1;
            s.launched = matches!(target, DebugTarget::Launch { .. });
            s.exit_code = None;
            s.pid = None;
            s.error = None;
            s.access_denied = false;
            s.thread = None;
            s.generation
        };
        if matches!(target, DebugTarget::Launch { .. }) {
            // Like Play: the editor needs the GPU.
            run_changed(&**self, true);
        }
        self.bus.send(UiEvent::ClearPane { pane: Pane::Debug });
        let what = match &target {
            DebugTarget::Launch { program, .. } => format!("> Debugging {}", program.display()),
            DebugTarget::Attach { process_id } => format!("> Attaching to process {process_id}"),
        };
        self.bus.lines(Pane::Debug, vec![Line::new(what, 'c')]);
        self.send_debug_state();
        let me = self.clone();
        let spawned = std::thread::Builder::new()
            .name("debug-start".into())
            .spawn(move || me.debug_run(generation, target));
        if let Err(e) = spawned {
            self.debug_fail(generation, format!("cannot start the session: {e}"));
        }
        Ok(())
    }

    fn debug_run(self: Arc<Self>, generation: u64, target: DebugTarget) {
        let live = match self.start_host(generation) {
            Ok(Some(live)) => live,
            // Stopped meanwhile: the host is quitting, its exit ends the session.
            Ok(None) => return,
            Err(e) => {
                // No host to wait for: the session ends here.
                self.debug_fail(generation, e);
                self.debug_finish(generation, None);
                return;
            }
        };
        if let Err((command, e)) = self.configure(generation, &live.client, &target) {
            let (error, denied) = start_failure(command, &e);
            if denied {
                let mut s = self.debug.st();
                if s.generation == generation {
                    s.access_denied = true;
                }
            }
            self.debug_fail(generation, error);
        }
    }

    /// Starts the host and keeps it in the session; a Stop that came first
    /// makes it quit at once (`None`).
    fn start_host(self: &Arc<Self>, generation: u64) -> Result<Option<Live>, String> {
        let exe = std::env::current_exe().map_err(|e| format!("cannot find Fennec: {e}"))?;
        let on_message = {
            let me = Arc::downgrade(self);
            move |m| {
                if let Some(me) = me.upgrade() {
                    me.on_host_message(generation, m);
                }
            }
        };
        let on_exit = {
            let me = Arc::downgrade(self);
            move |code, _killed| {
                if let Some(me) = me.upgrade() {
                    me.on_host_exit(generation, code);
                }
            }
        };
        let adapter = Adapter::start(&host_command(&exe), on_message, on_exit)
            .map_err(|e| format!("cannot start the debug host: {e}"))?;
        let live = Live {
            client: adapter.client,
            host: adapter.process,
        };
        let stopped = {
            let mut s = self.debug.st();
            if s.generation == generation {
                s.live = Some(live.clone());
            }
            (s.generation != generation || s.phase == Phase::Ending).then_some(s.launched)
        };
        if let Some(launched) = stopped {
            quit_host(live, launched);
            return Ok(None);
        }
        Ok(Some(live))
    }

    /// The requests that start a session; a failure names its request.
    fn configure(
        &self,
        generation: u64,
        client: &Client,
        target: &DebugTarget,
    ) -> Result<(), (&'static str, ClientError)> {
        let named = |command: &'static str| move |e| (command, e);
        client
            .call(
                "initialize",
                json!({
                    "clientID": "fennec",
                    "clientName": "Fennec",
                    "adapterID": "fennec-dbgeng",
                    "linesStartAt1": true,
                    "columnsStartAt1": true,
                    "pathFormat": "path",
                }),
            )
            .map_err(named("initialize"))?;
        let options = self.debug_options();
        let (command, arguments) = start_request(target, &options, &self.natvis_files(&options));
        client.call(command, arguments).map_err(named(command))?;
        let requests = self.debug.st().breakpoints.requests();
        for (file, asked) in requests {
            self.send_breakpoint_request(client, &file, asked)
                .map_err(named("setBreakpoints"))?;
        }
        client
            .call("configurationDone", json!({}))
            .map_err(named("configurationDone"))?;
        self.debug_step(generation, Step::Configured);
        Ok(())
    }

    /// Sends the breakpoints of `path` to the host and records its answer.
    fn send_file_breakpoints(&self, client: &Client, path: &str) -> Result<(), ClientError> {
        let asked = self.debug.st().breakpoints.request(path);
        self.send_breakpoint_request(client, path, asked)
    }

    /// Sends one `setBreakpoints` (`asked`) for `path` and records the
    /// answer.
    fn send_breakpoint_request(
        &self,
        client: &Client,
        path: &str,
        asked: Value,
    ) -> Result<(), ClientError> {
        // Sessions are Unreal only: the host looks for the file only in the
        // editor images of its module, not in every loaded module.
        let stems = fennec_unreal::modules::breakpoint_image_stems(Path::new(path));
        let asked = Breakpoints::with_image_stems(asked, &stems);
        let body = client.call("setBreakpoints", asked.clone())?;
        self.debug.st().breakpoints.answered(path, &asked, &body);
        self.send_breakpoints(path);
        Ok(())
    }

    // ---------------------------------------------------------------- stop

    /// Stop (or Detach): kills a launched debuggee, detaches from an
    /// attached one. The session ends when the host has quit.
    pub fn debug_stop(&self) {
        let ending = {
            let mut s = self.debug.st();
            match s.phase.next(Step::End) {
                Some(next) => {
                    s.phase = next;
                    Some((s.live.clone(), s.launched))
                }
                None => None,
            }
        };
        let Some((live, launched)) = ending else {
            return;
        };
        self.send_debug_state();
        self.bus.info(
            Pane::Debug,
            if launched {
                "Stopping…"
            } else {
                "Detaching…"
            },
        );
        // Not started yet: `start_host` sees the stop.
        if let Some(live) = live {
            quit_host(live, launched);
        }
    }

    /// The session fails: an error toast when it has ended.
    fn debug_fail(&self, generation: u64, error: String) {
        let ending = {
            let mut s = self.debug.st();
            if s.generation != generation {
                return;
            }
            if s.phase != Phase::Ending {
                s.error.get_or_insert(error.clone());
            }
            match s.phase.next(Step::End) {
                Some(next) => {
                    s.phase = next;
                    Some((s.live.clone(), s.launched))
                }
                None => None,
            }
        };
        log::warn!("debug: {error}");
        if let Some((live, launched)) = ending {
            self.send_debug_state();
            if let Some(live) = live {
                quit_host(live, launched);
            }
        }
    }

    // -------------------------------------------------------------- events

    fn on_host_message(self: &Arc<Self>, generation: u64, message: Incoming) {
        match message {
            Incoming::Event { event, body } => {
                self.on_host_event(generation, HostEvent::parse(&event, &body));
            }
            // Its output ended: it is quitting or dead; `on_host_exit` ends
            // the session.
            Incoming::Closed(why) => {
                let unexpected = self.debug.st().phase != Phase::Ending;
                if unexpected {
                    self.debug_fail(
                        generation,
                        format!("the debug host stopped answering ({why})"),
                    );
                }
            }
        }
    }

    fn on_host_event(self: &Arc<Self>, generation: u64, event: HostEvent) {
        if self.debug.st().generation != generation {
            return;
        }
        match event {
            HostEvent::Stopped {
                thread_id,
                reason,
                description,
                text,
            } => {
                if !self.debug_step(generation, Step::Stopped) {
                    return;
                }
                let (seq, live) = {
                    let mut s = self.debug.st();
                    s.stop_seq += 1;
                    s.thread = Some(thread_id);
                    (s.stop_seq, s.live.clone())
                };
                let stop = Stopped {
                    thread_id,
                    reason,
                    description,
                    text,
                };
                let Some(live) = live else { return };
                // The stack is asked for from a thread of its own: this is
                // the client's reader thread, which brings the answer.
                let me = self.clone();
                let spawned = std::thread::Builder::new()
                    .name("debug-stop".into())
                    .spawn(move || me.report_stop(generation, seq, &live.client, stop));
                if let Err(e) = spawned {
                    log::error!("debug: cannot read the stop: {e}");
                }
            }
            HostEvent::Continued => {
                let mut s = self.debug.st();
                if s.generation == generation && s.phase == Phase::Paused {
                    s.stop_seq += 1;
                    s.thread = None;
                }
                drop(s);
                self.debug_step(generation, Step::Continued);
            }
            HostEvent::Breakpoint(state) => {
                let path = self.debug.st().breakpoints.changed(&state);
                if let Some(path) = path {
                    self.send_breakpoints(&path);
                }
            }
            HostEvent::Output { category, text } => {
                let level = output_level(&category);
                let lines = output_lines(&text)
                    .into_iter()
                    .map(|l| Line::new(l, level))
                    .collect();
                self.bus.lines(Pane::Debug, lines);
            }
            HostEvent::Exited { code } => self.debug.st().exit_code = Some(code),
            // The debuggee is gone: the host quits once told to.
            HostEvent::Terminated => {
                let ending = {
                    let mut s = self.debug.st();
                    match s.phase.next(Step::End) {
                        Some(next) => {
                            s.phase = next;
                            s.live.clone()
                        }
                        None => None,
                    }
                };
                if let Some(live) = ending {
                    self.send_debug_state();
                    quit_host(live, false);
                }
            }
            HostEvent::Process { pid } => self.debug.st().pid = Some(pid),
            HostEvent::Initialized | HostEvent::Other(_) => {}
        }
    }

    /// Tells a stop to the UI once the stack says where it is, unless the
    /// debuggee went on meanwhile; brings the window to the front (setting
    /// `notifications.focus_on_debug_stop`).
    fn report_stop(&self, generation: u64, seq: u64, client: &Client, stop: Stopped) {
        let asked = json!({"threadId": stop.thread_id, "levels": STACK_PAGE});
        let (location, stack) = match client.call("stackTrace", asked) {
            Ok(body) => (self.stop_location(&body), self.stack_page(seq, 0, &body)),
            Err(e) => {
                log::warn!("debug: stackTrace at a stop: {e}");
                (None, None)
            }
        };
        {
            let s = self.debug.st();
            if s.generation != generation || s.stop_seq != seq || s.phase != Phase::Paused {
                return;
            }
        }
        let mut what = match &stop.description {
            Some(d) => format!("Paused: {} ({d})", stop.reason),
            None => format!("Paused: {}", stop.reason),
        };
        if let Some(l) = &location {
            what.push_str(&format!(" at {}:{}", l.path, l.line));
        }
        self.bus.info(Pane::Debug, what);
        self.bus.send(UiEvent::DebugStopped {
            stop: seq,
            thread_id: stop.thread_id,
            reason: stop.reason,
            description: stop.description,
            text: stop.text,
            location,
            stack,
        });
        let focus = self
            .core
            .settings
            .lock()
            .expect("settings")
            .notifications
            .focus_on_debug_stop;
        if focus {
            crate::core::focus_window(&self.label);
        }
    }

    /// The location of a stop, from a `stackTrace` answer.
    fn stop_location(&self, stack: &Value) -> Option<DebugLocation> {
        let (root, engine) = self.breakpoint_bases()?;
        let found = fennec_debug::location::stop_location(stack, &root, engine.as_deref(), &|p| {
            p.is_file()
        })?;
        Some(DebugLocation {
            path: found.path.display().to_string(),
            line: found.line,
            frame: u32::try_from(found.frame).unwrap_or(u32::MAX),
        })
    }

    /// A page of the call stack from a `stackTrace` answer.
    fn stack_page(&self, seq: u64, start: u32, body: &Value) -> Option<DebugStack> {
        let (root, engine) = self.breakpoint_bases()?;
        let (frames, total) = stack_view(body, &root, engine.as_deref(), &|p| p.is_file());
        Some(DebugStack {
            stop: seq,
            start,
            frames,
            total,
        })
    }

    /// "Load more" of the call stack: the next page of the stopped
    /// thread's frames from `start`, while the stop `stop` holds. Waits for
    /// the host: call it off the main thread.
    pub fn debug_stack(&self, stop: u64, start: u32) -> Result<DebugStack, String> {
        let current = || {
            let s = self.debug.st();
            let holds = s.phase == Phase::Paused && s.stop_seq == stop;
            holds.then(|| (s.live.clone(), s.thread))
        };
        let (Some(live), Some(thread)) = current().ok_or("the debuggee went on")? else {
            return Err("no debug session is paused".into());
        };
        let asked = json!({"threadId": thread, "startFrame": start, "levels": STACK_PAGE});
        let body = live
            .client
            .call("stackTrace", asked)
            .map_err(|e| e.to_string())?;
        // Gone on meanwhile: its frame ids no longer hold.
        current().ok_or("the debuggee went on")?;
        self.stack_page(stop, start, &body)
            .ok_or_else(|| "no Unreal project is open".into())
    }

    // -------------------------------------------------------------- locals

    /// The live host while the stop `stop` holds.
    fn paused_host(&self, stop: u64) -> Result<Live, String> {
        let s = self.debug.st();
        if s.phase != Phase::Paused {
            return Err("no debug session is paused".into());
        }
        if s.stop_seq != stop {
            return Err("the debuggee went on".into());
        }
        s.live
            .clone()
            .ok_or_else(|| "no debug session is paused".into())
    }

    /// The first page of the locals of frame `frame` (its host id) of the
    /// stop `stop`. Waits for the host: call it off the main thread.
    pub fn debug_locals(&self, stop: u64, frame: i64) -> Result<DebugVariables, String> {
        let live = self.paused_host(stop)?;
        let scopes = live
            .client
            .call("scopes", json!({"frameId": frame}))
            .map_err(|e| e.to_string())?;
        let reference = scopes
            .pointer("/scopes/0/variablesReference")
            .and_then(Value::as_i64)
            .ok_or("this frame has no locals")?;
        self.read_variables(&live, stop, reference, 0)
    }

    /// Children of `reference` from `start` (a page), while the stop
    /// `stop` holds. Waits for the host: call it off the main thread.
    pub fn debug_variables(
        &self,
        stop: u64,
        reference: i64,
        start: u32,
    ) -> Result<DebugVariables, String> {
        let live = self.paused_host(stop)?;
        self.read_variables(&live, stop, reference, start)
    }

    fn read_variables(
        &self,
        live: &Live,
        stop: u64,
        reference: i64,
        start: u32,
    ) -> Result<DebugVariables, String> {
        let asked = json!({"variablesReference": reference, "start": start,
                           "count": values::PAGE});
        let body = live
            .client
            .call("variables", asked)
            .map_err(|e| e.to_string())?;
        // Gone on meanwhile: its references no longer hold.
        self.paused_host(stop)?;
        Ok(variables_view(stop, reference, start, &body))
    }

    // ------------------------------------------------------------ control

    /// Continue (F5 while paused).
    pub fn debug_continue(self: &Arc<Self>) {
        self.debug_control("continue", Phase::Paused);
    }

    /// Pause (Ctrl+Alt+Pause) while the debuggee runs.
    pub fn debug_pause(self: &Arc<Self>) {
        self.debug_control("pause", Phase::Running);
    }

    /// Step over, into or out, while paused.
    pub fn debug_step_once(self: &Arc<Self>, kind: DebugStepKind) {
        self.debug_control(kind.command(), Phase::Paused);
    }

    /// Sends `command` to the host when the session is in `phase` (else
    /// does nothing: the key or button no longer applies), from a thread of
    /// its own. The host's events tell the result.
    fn debug_control(self: &Arc<Self>, command: &'static str, phase: Phase) {
        let (live, thread) = {
            let s = self.debug.st();
            if s.phase != phase {
                log::debug!("debug: {command} ignored while {:?}", s.phase);
                return;
            }
            let Some(live) = s.live.clone() else { return };
            (live, s.thread)
        };
        let arguments = match thread {
            Some(t) => json!({"threadId": t}),
            None => json!({}),
        };
        let me = Arc::downgrade(self);
        let spawned = std::thread::Builder::new()
            .name("debug-control".into())
            .spawn(move || {
                if let Err(e) = live.client.call(command, arguments) {
                    log::warn!("debug: {command}: {e}");
                    if let Some(me) = me.upgrade() {
                        me.bus.lines(
                            Pane::Debug,
                            vec![Line::new(format!("{command} failed: {e}"), 'w')],
                        );
                    }
                }
            });
        if let Err(e) = spawned {
            log::error!("debug: cannot send {command}: {e}");
        }
    }

    /// The host process ended: the session ends, whatever ended it.
    fn on_host_exit(&self, generation: u64, code: Option<i32>) {
        let unexpected = {
            let s = self.debug.st();
            s.generation == generation && s.phase != Phase::Ending
        };
        if unexpected {
            self.debug_fail(
                generation,
                format!(
                    "the debug host stopped (exit code {})",
                    code.map_or("-".into(), |c| c.to_string())
                ),
            );
        }
        self.debug_finish(generation, code);
    }

    fn debug_finish(&self, generation: u64, host_code: Option<i32>) {
        let ended = {
            let mut s = self.debug.st();
            if s.generation != generation {
                return;
            }
            let Some(next) = s.phase.next(Step::Ended) else {
                return;
            };
            s.phase = next;
            // Dropping the host's job kills what is left in it.
            s.live = None;
            s.breakpoints.unbind_all();
            (
                s.launched,
                s.exit_code.take(),
                s.error.take(),
                std::mem::take(&mut s.access_denied),
                s.breakpoints.files(),
            )
        };
        let (launched, exit_code, error, access_denied, files) = ended;
        log::info!("debug: session ended (host exit code {host_code:?})");
        if launched {
            run_changed(self, false);
        }
        let line = match (&error, exit_code) {
            (Some(e), _) => Line::new(format!("Session failed: {e}"), 'e'),
            (None, Some(code)) => Line::new(format!("Exited with code {code}"), 'i'),
            (None, None) if !launched => Line::new("Detached", 'i'),
            (None, None) => Line::new("Session ended", 'i'),
        };
        self.bus.lines(Pane::Debug, vec![line]);
        self.send_debug_state();
        for f in files {
            self.send_breakpoints(&f);
        }
        self.bus.send(UiEvent::DebugEnded {
            exit_code,
            detached: !launched,
            error,
            access_denied,
        });
    }

    // --------------------------------------------------------- breakpoints

    /// Replaces the breakpoints of `path` (a C++ file of the project or
    /// the engine), saves them and sends them at once to a running session.
    pub fn debug_set_breakpoints(
        self: &Arc<Self>,
        path: String,
        lines: Vec<u32>,
    ) -> Result<(), String> {
        if !self.debug_enabled() {
            return Err("the debug module is off".into());
        }
        let (root, engine) = self
            .breakpoint_bases()
            .ok_or("breakpoints are available in Unreal projects")?;
        if breakpoints::saved_path(Path::new(&path), &root, engine.as_deref()).is_none() {
            return Err(format!(
                "breakpoints go in the C++ files of the project and the engine: {path}"
            ));
        }
        let live = {
            let mut s = self.debug.st();
            s.breakpoints.set(&path, &lines);
            // Before the host is up, `configure` sends them all.
            s.live.clone().filter(|_| s.phase != Phase::Ending)
        };
        self.send_breakpoints(&path);
        self.save_breakpoints(&root, engine.as_deref());
        if let Some(live) = live {
            self.send_in_background(live, vec![path]);
        }
        Ok(())
    }

    /// Palette "Remove all breakpoints": every file is cleared, in the
    /// session too.
    pub fn debug_clear_breakpoints(self: &Arc<Self>) {
        let (files, live) = {
            let mut s = self.debug.st();
            let files = s.breakpoints.files();
            for f in &files {
                s.breakpoints.set(f, &[]);
            }
            (files, s.live.clone().filter(|_| s.phase != Phase::Ending))
        };
        for f in &files {
            self.send_breakpoints(f);
        }
        if let Some((root, engine)) = self.breakpoint_bases() {
            self.save_breakpoints(&root, engine.as_deref());
        }
        if let Some(live) = live
            && !files.is_empty()
        {
            self.send_in_background(live, files);
        }
    }

    /// Sends the breakpoints of `files` to the host, one `setBreakpoints`
    /// each, from a thread of their own.
    fn send_in_background(self: &Arc<Self>, live: Live, files: Vec<String>) {
        let me = Arc::downgrade(self);
        let spawned = std::thread::Builder::new()
            .name("debug-breakpoints".into())
            .spawn(move || {
                let Some(me) = me.upgrade() else { return };
                for path in files {
                    if let Err(e) = me.send_file_breakpoints(&live.client, &path) {
                        log::warn!("debug: setBreakpoints {path}: {e}");
                    }
                }
            });
        if let Err(e) = spawned {
            log::error!("debug: cannot send breakpoints: {e}");
        }
    }

    /// Writes the breakpoints in the project state.
    fn save_breakpoints(&self, root: &Path, engine: Option<&Path>) {
        let _saving = self.debug.saving.lock().expect("debug saving");
        let saved = self.debug.st().breakpoints.saved(root, engine);
        self.update_project_state(|st| st.breakpoints = saved);
    }

    /// Loads the saved breakpoints of the open Unreal project, while the
    /// module is on and no session runs (the project opened, or the module
    /// was turned on).
    pub fn debug_load(&self) {
        if !self.debug_enabled() {
            return;
        }
        let Some((root, engine)) = self.breakpoint_bases() else {
            return;
        };
        let saved = self.core.store.project_state(&root).breakpoints;
        let files = {
            let mut s = self.debug.st();
            if s.phase.is_active() {
                return;
            }
            s.breakpoints.load(&saved, &root, engine.as_deref());
            s.breakpoints.files()
        };
        for f in files {
            self.send_breakpoints(&f);
        }
    }

    // --------------------------------------------------------------- close

    /// The project closes or the module is turned off: the session is
    /// stopped (a launched debuggee killed, an attached one detached) and
    /// the breakpoints forgotten. Nothing is left allocated.
    pub(super) fn debug_close(&self) {
        let ending = {
            let mut s = self.debug.st();
            let ending = s.live.take().map(|l| (l, s.launched));
            // Callbacks of this session are ignored from now on.
            let generation = s.generation + 1;
            *s = DebugState {
                generation,
                ..DebugState::default()
            };
            ending
        };
        if let Some((live, launched)) = ending {
            quit_host(live, launched);
        }
    }

    /// The `debug` module was turned off.
    pub fn debug_module_off(&self) {
        let was_active = self.debug_active();
        self.debug_close();
        if was_active {
            self.send_debug_state();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_and_attach_requests() {
        let target = DebugTarget::Launch {
            program: PathBuf::from(r"C:\UE\UnrealEditor.exe"),
            args: vec!["C:/P/P.uproject".into(), "-log".into()],
            cwd: PathBuf::from(r"C:\UE"),
            env: vec![("A".into(), "1".into())],
        };
        let options = fennec_debug::DebugOptions::default();
        let natvis = vec![PathBuf::from(
            r"C:\UE\Engine\Extras\VisualStudioDebugging\Unreal.natvis",
        )];
        let (command, args) = start_request(&target, &options, &natvis);
        assert_eq!(command, "launch");
        assert_eq!(
            args,
            json!({"program": r"C:\UE\UnrealEditor.exe", "args": ["C:/P/P.uproject", "-log"],
                   "cwd": r"C:\UE", "env": {"A": "1"}, "msSymbolServer": false,
                   "stopOnEnsure": true,
                   "natvis": [r"C:\UE\Engine\Extras\VisualStudioDebugging\Unreal.natvis"]})
        );
        let options = fennec_debug::DebugOptions {
            ms_symbol_server: true,
            stop_on_ensure: false,
            ..Default::default()
        };
        let (command, args) = start_request(&DebugTarget::Attach { process_id: 42 }, &options, &[]);
        assert_eq!(command, "attach");
        assert_eq!(
            args,
            json!({"processId": 42, "msSymbolServer": true, "stopOnEnsure": false,
                   "natvis": []})
        );
    }

    fn fake_engine(root: &Path, installed: bool) -> EngineInstall {
        std::fs::create_dir_all(root.join("Engine/Build")).unwrap();
        std::fs::write(
            root.join("Engine/Build/Build.version"),
            r#"{"MajorVersion":5,"MinorVersion":5,"PatchVersion":4}"#,
        )
        .unwrap();
        if installed {
            std::fs::write(root.join("Engine/Build/InstalledBuild.txt"), "").unwrap();
        }
        EngineInstall::from_root(root.to_path_buf(), if installed { "5.5" } else { "" }).unwrap()
    }

    #[test]
    fn debug_launches_the_command_of_play() {
        use fennec_core::{Action, Project, Selection, split_args};
        use std::sync::atomic::Ordering;
        let t = tempfile::tempdir().unwrap();
        let engine = fake_engine(&t.path().join("UE"), true);
        let options = Arc::new(fennec_unreal::LaunchOptions::default());
        options.remote_execution.store(true, Ordering::Relaxed);
        let file = t.path().join("Game/Bastion.uproject");
        let project = UnrealProject::new(file.clone(), engine, Vec::new(), options);
        let selection = Selection {
            configuration: "DebugGame".into(),
            platform: "Win64".into(),
            target: "BastionEditor".into(),
        };
        let spec = project
            .command(
                Action::Run {
                    mode: RunMode::Editor,
                },
                &selection,
            )
            .unwrap();
        let play = project.with_launch_args(spec, &split_args("-NoSplash -ExecCmds=\"a b\""));
        let DebugTarget::Launch {
            program,
            args,
            cwd,
            env,
        } = launch_target(&play)
        else {
            panic!("a launch");
        };
        assert_eq!(program, play.program);
        assert!(program.ends_with("Engine/Binaries/Win64/UnrealEditor-Win64-DebugGame.exe"));
        assert_eq!(args, play.args);
        assert_eq!(args[0], file.display().to_string());
        // Python remote execution as usual, then the user's arguments.
        assert!(args.iter().any(|a| a.contains("bRemoteExecution=True")));
        assert_eq!(args[args.len() - 2..], ["-NoSplash", "-ExecCmds=a b"]);
        assert_eq!(cwd, t.path().join("Game"));
        assert_eq!(env, play.env);
    }

    #[test]
    fn the_symbols_notice_depends_on_the_engine() {
        let t = tempfile::tempdir().unwrap();
        let launcher = fake_engine(&t.path().join("UE_5.5"), true);
        let (key, kind) = symbols_notice(&launcher, "").unwrap();
        assert_eq!(kind, DebugEngineKind::Launcher);
        assert_eq!(key, launcher.build_key());
        // Turned off for this build.
        assert!(symbols_notice(&launcher, &format!("other\n{key}")).is_none());
        // With the symbols: nothing to say.
        std::fs::create_dir_all(launcher.root.join("Engine/Binaries/Win64")).unwrap();
        std::fs::write(launcher.root.join(fennec_unreal::engine::SYMBOLS_PROBE), "").unwrap();
        assert!(symbols_notice(&launcher, "").is_none());

        let source = fake_engine(&t.path().join("Source"), false);
        assert_eq!(
            symbols_notice(&source, "").map(|n| n.1),
            Some(DebugEngineKind::Source)
        );
        let custom_root = t.path().join("Powerz");
        fake_engine(&custom_root, true);
        let custom = EngineInstall::from_root(custom_root, "Powerz_UE5.7").unwrap();
        assert_eq!(
            symbols_notice(&custom, "").map(|n| n.1),
            Some(DebugEngineKind::CustomInstalled)
        );
    }

    #[test]
    fn the_target_is_read_from_the_frontend() {
        let t: DebugTarget =
            serde_json::from_value(json!({"kind": "attach", "processId": 7})).unwrap();
        assert!(matches!(t, DebugTarget::Attach { process_id: 7 }));
    }

    #[test]
    fn steps_map_to_their_dap_requests() {
        let kind = |v: Value| serde_json::from_value::<DebugStepKind>(v).unwrap();
        assert_eq!(kind(json!("over")).command(), "next");
        assert_eq!(kind(json!("into")).command(), "stepIn");
        assert_eq!(kind(json!("out")).command(), "stepOut");
    }

    #[test]
    fn frames_are_resolved_in_the_project_and_the_engine() {
        let root = Path::new(r"C:\Dev\Bastion");
        let engine = Path::new(r"C:\Epic\UE_5.5");
        let exists = |p: &Path| {
            p == root.join(r"Source\Bastion\Hero.cpp")
                || p == engine.join(r"Engine\Source\Runtime\Engine\Private\Actor.cpp")
        };
        let body = json!({"totalFrames": 3, "stackFrames": [
            {"id": 1, "name": "Bastion!AHero::Tick", "line": 42, "moduleId": "UnrealEditor-Bastion.dll",
             "source": {"path": r"C:\Dev\Bastion\Source\Bastion\Hero.cpp"}},
            {"id": 2, "name": "UnrealEditor_Engine!AActor::TickActor", "line": 9,
             "source": {"path": r"D:\build\++UE5\Sync\Engine\Source\Runtime\Engine\Private\Actor.cpp"}},
            {"id": 3, "name": "kernel32.dll+0x1234", "line": 0, "moduleId": "kernel32.dll"},
        ]});
        let (frames, total) = stack_view(&body, root, Some(engine), &exists);
        assert_eq!(total, 3);
        let origins: Vec<_> = frames.iter().map(|f| f.origin).collect();
        assert_eq!(
            origins,
            [
                DebugFrameOrigin::Project,
                DebugFrameOrigin::Engine,
                DebugFrameOrigin::Other
            ]
        );
        assert_eq!(
            frames[1].path.as_deref(),
            Some(r"C:\Epic\UE_5.5\Engine\Source\Runtime\Engine\Private\Actor.cpp")
        );
        assert_eq!(frames[2].function, "kernel32.dll+0x1234");
        assert_eq!(frames[2].path, None);
    }

    #[test]
    fn variables_are_read_for_the_ui() {
        let body = json!({"variables": [
            {"name": "Name", "value": "\"Bastion\"", "type": "FString", "variablesReference": 4},
            {"name": "Health", "value": "<optimized away>", "type": "float", "variablesReference": 0},
        ], "more": true});
        let view = variables_view(3, 2, 100, &body);
        assert_eq!(view.stop, 3);
        assert_eq!(view.reference, 2);
        assert_eq!(view.start, 100);
        assert!(view.more);
        assert_eq!(
            view.variables[0],
            DebugVariable {
                name: "Name".into(),
                value: "\"Bastion\"".into(),
                type_name: "FString".into(),
                reference: 4,
                unavailable: None,
            }
        );
        assert_eq!(
            view.variables[1].unavailable,
            Some(DebugUnavailable::OptimizedAway)
        );
    }

    #[test]
    fn a_denied_attach_says_to_run_as_administrator() {
        let denied =
            ClientError::Failed("cannot attach to process 42: Accès refusé. (0x80070005)".into());
        let (message, access_denied) = start_failure("attach", &denied);
        assert!(access_denied);
        assert!(message.contains("run Fennec as administrator"), "{message}");
        // Another failure of attach is told as the host said it.
        let gone = ClientError::Failed("cannot attach to process 42: (0x80070057)".into());
        assert_eq!(
            start_failure("attach", &gone),
            ("cannot attach to process 42: (0x80070057)".into(), false)
        );
        // The same code from another request is not an attach.
        let (_, access_denied) = start_failure("launch", &denied);
        assert!(!access_denied);
        let (message, access_denied) = start_failure("attach", &ClientError::Closed("eof".into()));
        assert!(!access_denied);
        assert_eq!(message, ClientError::Closed("eof".into()).to_string());
    }

    #[test]
    fn detaching_never_asks_to_terminate() {
        // Every end of a session (Stop / Detach, a failure, the project
        // closing, the module turned off, the debuggee gone) goes through
        // `quit_host` with the session's `launched`.
        assert_eq!(
            disconnect_arguments(false),
            json!({"terminateDebuggee": false})
        );
        assert_eq!(
            disconnect_arguments(true),
            json!({"terminateDebuggee": true})
        );
    }

    #[test]
    fn processes_are_shown_with_what_makes_them_first() {
        let view = DebugProcess::from(ProcessInfo {
            pid: 7,
            name: "UnrealEditor.exe".into(),
            path: Some(PathBuf::from(
                r"C:\UE\Engine\Binaries\Win64\UnrealEditor.exe",
            )),
            title: Some("Bastion - Unreal Editor".into()),
            loads_project: true,
        });
        assert!(view.editor);
        assert!(view.project);
        assert_eq!(
            view.path.as_deref(),
            Some(r"C:\UE\Engine\Binaries\Win64\UnrealEditor.exe")
        );
    }

    #[test]
    fn output_categories_map_to_console_levels() {
        assert_eq!(output_level("stderr"), 'w');
        assert_eq!(output_level("console"), 'l');
        assert_eq!(output_level("stdout"), 'l');
    }
}

//! Build / run / editor part of a session: the build and run processes, the
//! log tails, the editor monitor and the problems they find.

use super::{Session, build_changed, now_ms, run_changed};
use crate::errors;
use crate::events::{Line, Pane, UiEvent};
use fennec_core::{Action, CommandSpec, Project, RunMode, split_args};
use fennec_diagnostics::{
    BuildEvent, BuildLineParser, Diagnostic, DiagnosticFormat, LogVerbosity, ProblemSource,
    ProblemStore, Severity, UnrealLogParser, is_live_coding_block,
};
use fennec_runner::{ProcessEvent, ProcessHandle, Stream};
use fennec_unreal::editor_process::editor_running;
use fennec_unreal::live_coding::parse_live_coding_line;
use fennec_unreal::log_tail::{TailEvent, spawn_tail};
use fennec_unreal::{UnrealProject, settings as ue};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// What `build` / `play` did, so the UI can follow up.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Outcome {
    Started,
    /// Live Coding was triggered in the running editor instead of a build.
    LiveCoding,
    /// The user must choose between Live Coding and cancelling.
    AskLiveCoding,
    /// Nothing started; a notice explains why.
    Blocked,
    /// The editor is already running: it was brought to the front.
    FocusedEditor,
}

#[derive(Default)]
pub(super) struct BuildPart {
    state: Mutex<BuildState>,
    problems: Mutex<ProblemStore>,
    /// Whether an editor of the project runs, kept by the editor monitor; the
    /// log tails poll faster while it is set.
    editor_running: Arc<AtomicBool>,
    /// Held by `build` and `play` from start to end: they run off the main
    /// thread, two clicks must not both start a build.
    starting: Mutex<()>,
    /// The Live Coding compile under way, if any (see `unreal.rs`).
    pub(super) live_coding: Mutex<super::unreal::LiveCodingState>,
}

/// What starts once the current build succeeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    /// Play / Run.
    Run(RunMode),
    /// Debug: the editor under the debug host (module `debug`).
    Debug,
    /// The Unreal plugin: installed in the engine, then chosen.
    SourceAccess,
}

#[derive(Default)]
struct BuildState {
    build: Option<ProcessHandle>,
    run: Option<ProcessHandle>,
    run_tail: Option<Arc<AtomicBool>>,
    editor_tail: Option<Arc<AtomicBool>>,
    monitor: Option<Arc<AtomicBool>>,
    /// Launch after the current build succeeds.
    pending: Option<Pending>,
    /// Sources that already raised their first-error toast this session.
    alerted: HashSet<ProblemSource>,
}

impl BuildPart {
    fn st(&self) -> MutexGuard<'_, BuildState> {
        self.state.lock().expect("build state")
    }

    fn problems(&self) -> MutexGuard<'_, ProblemStore> {
        self.problems.lock().expect("problems")
    }
}

/// Editor monitor period: 2 s while an editor of the project runs, 4 s otherwise.
fn monitor_interval(editor_running: bool) -> Duration {
    Duration::from_secs(if editor_running { 2 } else { 4 })
}

fn level_of(v: LogVerbosity) -> char {
    match v {
        LogVerbosity::VeryVerbose | LogVerbosity::Verbose => 'v',
        LogVerbosity::Log => 'l',
        LogVerbosity::Display => 'd',
        LogVerbosity::Warning => 'w',
        LogVerbosity::Error => 'e',
        LogVerbosity::Fatal => 'f',
    }
}

fn level_of_severity(s: Severity) -> char {
    match s {
        Severity::Info => 'l',
        Severity::Warning => 'w',
        Severity::Error => 'e',
        Severity::Crash => 'f',
    }
}

impl Session {
    /// Stops the log tails, the monitor and the build; forgets the run (a
    /// running editor or game is left alone).
    pub(super) fn build_close(&self) {
        let mut s = self.build.st();
        for flag in [s.editor_tail.take(), s.run_tail.take(), s.monitor.take()]
            .into_iter()
            .flatten()
        {
            flag.store(false, Ordering::Relaxed);
        }
        if let Some(b) = s.build.take() {
            b.kill();
        }
        s.run = None;
        s.pending = None;
        *self.build.live_coding.lock().expect("live coding") = Default::default();
        s.alerted.clear();
    }

    /// A build of Fennec's is running.
    pub(super) fn build_running(&self) -> bool {
        self.build
            .st()
            .build
            .as_ref()
            .is_some_and(ProcessHandle::is_running)
    }

    /// The process of the Play / Run started by Fennec, while it runs.
    pub(super) fn own_run_pid(&self) -> Option<u32> {
        self.build
            .st()
            .run
            .as_ref()
            .filter(|h| h.is_running())
            .map(ProcessHandle::pid)
    }

    pub(super) fn run_running(&self) -> bool {
        self.build
            .st()
            .run
            .as_ref()
            .is_some_and(ProcessHandle::is_running)
    }

    // ------------------------------------------------------------ problems

    pub fn problems(&self) -> Vec<fennec_diagnostics::Problem> {
        self.build.problems().all().to_vec()
    }

    pub(super) fn reset_problems(&self) {
        *self.build.problems() = ProblemStore::new();
    }

    fn clear_problems(&self, source: ProblemSource) {
        self.build.problems().clear_source(source);
        self.build.st().alerted.remove(&source);
        self.bus.send(UiEvent::ProblemsCleared { source });
    }

    pub fn clear_problems_cmd(&self, source: ProblemSource) {
        self.clear_problems(source);
    }

    /// Records a problem and raises alerts for new ones. Returns its id.
    fn add_problem(&self, source: ProblemSource, d: Diagnostic, cwd: Option<&Path>) -> u64 {
        self.record_problem(source, d, cwd, true)
    }

    /// Like [`Self::add_problem`]; `alert = false` records silently (history
    /// replayed when the project opens must not raise toasts or notifications).
    fn record_problem(
        &self,
        source: ProblemSource,
        mut d: Diagnostic,
        cwd: Option<&Path>,
        alert: bool,
    ) -> u64 {
        if let (Some(loc), Some(cwd)) = (d.location.as_mut(), cwd)
            && loc.file.is_relative()
        {
            loc.file = cwd.join(&loc.file);
        }
        let severity = d.severity;
        let message = d.message.clone();
        let (out, problem) = {
            let mut store = self.build.problems();
            let out = store.add(source, d, now_ms());
            (out, store.get(out.id).cloned())
        };
        if let Some(problem) = problem {
            self.bus.send(UiEvent::Problem { problem });
        }
        if !alert {
            return out.id;
        }
        if out.is_new && severity >= Severity::Warning {
            let first = severity >= Severity::Error && self.build.st().alerted.insert(source);
            self.bus.send(UiEvent::Alert {
                severity,
                problem_id: Some(out.id),
                message,
                first_in_session: first,
            });
        }
        out.id
    }

    fn add_detail(&self, id: u64, detail: String) {
        let problem = {
            let mut store = self.build.problems();
            store.add_detail(id, detail);
            store.get(id).cloned()
        };
        if let Some(problem) = problem {
            self.bus.send(UiEvent::Problem { problem });
        }
    }

    // --------------------------------------------------------------- build

    pub(super) fn editor_running(&self) -> bool {
        self.unreal()
            .and_then(|p| {
                p.as_any()
                    .downcast_ref::<UnrealProject>()
                    .and_then(UnrealProject::editor_running)
            })
            .unwrap_or(false)
    }

    /// Build, Rebuild or Clean. `strategy` answers a previous `AskLiveCoding`.
    pub fn build(
        self: &Arc<Self>,
        action: Action,
        strategy: Option<&str>,
    ) -> Result<Outcome, String> {
        let _starting = self.build.starting.lock().expect("starting");
        let project = self.project().ok_or(errors::NO_PROJECT)?;
        if self.build_running() {
            return Err(errors::BUILD_RUNNING.into());
        }
        if self.unreal().is_some() && self.editor_running() {
            if action == Action::Clean {
                self.bus
                    .notice("notice.editorRunningClean", None, Some("focusEditor"));
                return Ok(Outcome::Blocked);
            }
            let setting = self
                .core
                .module_value(fennec_unreal::MODULE_ID, ue::BUILD_WHILE_EDITOR_OPEN);
            let choice = strategy.unwrap_or(setting.as_str().unwrap_or("live_coding"));
            return Ok(match choice {
                "live_coding" => self.live_coding(),
                "ask" => Outcome::AskLiveCoding,
                "cancel" => Outcome::Blocked,
                _ => {
                    self.bus
                        .notice("notice.liveCodingActive", None, Some("focusEditor"));
                    Outcome::Blocked
                }
            });
        }
        // Like Play: the editor above goes through Live Coding; anything
        // else being debugged holds the binaries a build would write.
        if self.debug_active() {
            self.bus.notice("notice.debugSessionActive", None, None);
            return Ok(Outcome::Blocked);
        }
        let selection = self.selection().ok_or(errors::NO_SELECTION)?;
        let spec = project
            .command(action, &selection)
            .map_err(|e| e.to_string())?;
        let label = match action {
            Action::Build => "build",
            Action::Rebuild => "rebuild",
            Action::Clean => "clean",
            Action::Run { .. } => "run",
        };
        self.spawn_build(spec, label)?;
        Ok(Outcome::Started)
    }

    /// Runs a command in the Build pane, parsing compiler output.
    pub fn spawn_build(self: &Arc<Self>, spec: CommandSpec, label: &str) -> Result<(), String> {
        self.clear_problems(ProblemSource::Build);
        self.bus.send(UiEvent::ClearPane { pane: Pane::Build });
        self.bus.lines(
            Pane::Build,
            vec![Line::new(format!("> {}", spec.display()), 'c')],
        );

        let parser = Mutex::new(BuildLineParser::new());
        let last_problem: Mutex<Option<u64>> = Mutex::new(None);
        let me = self.clone();
        let cwd = spec.cwd.clone();
        let parse = spec.format == DiagnosticFormat::Compiler;
        let label_owned = label.to_string();
        let started = std::time::Instant::now();
        let handle = fennec_runner::spawn(&spec, move |e| match e {
            ProcessEvent::Line { text, stream } => {
                let mut line = Line::new(text, if stream == Stream::Stderr { 'w' } else { 'l' });
                if is_live_coding_block(&line.t) {
                    me.bus
                        .notice("notice.liveCodingActive", None, Some("liveCoding"));
                }
                if parse {
                    match parser.lock().expect("parser").feed(&line.t) {
                        Some(BuildEvent::New(d)) => {
                            line.l = level_of_severity(d.severity);
                            let id = me.add_problem(ProblemSource::Build, d, Some(&cwd));
                            line.p = Some(id);
                            *last_problem.lock().expect("last") = Some(id);
                        }
                        Some(BuildEvent::Detail(s)) => {
                            if let Some(id) = *last_problem.lock().expect("last") {
                                me.add_detail(id, s);
                                line.p = Some(id);
                            }
                        }
                        None => {}
                    }
                }
                me.bus.lines(Pane::Build, vec![line]);
            }
            ProcessEvent::Exited { code, killed } => {
                let secs = started.elapsed().as_secs_f32();
                let ok = code == Some(0) && !killed;
                me.bus.lines(
                    Pane::Build,
                    vec![Line::new(
                        format!(
                            "{} ({secs:.1}s, exit code {})",
                            if ok {
                                "Done"
                            } else if killed {
                                "Stopped"
                            } else {
                                "Failed"
                            },
                            code.map_or("-".into(), |c| c.to_string())
                        ),
                        if ok { 'i' } else { 'e' },
                    )],
                );
                // Start a pending Play first: the UI then never sees a moment
                // where nothing runs, so Play cannot be clicked again.
                build_changed(&*me, false);
                me.after_build(ok);
                me.bus.send(UiEvent::Process {
                    pane: Pane::Build,
                    running: false,
                    code,
                    killed,
                    label: label_owned.clone(),
                });
            }
        })
        .map_err(|e| {
            errors::with(
                errors::CANNOT_START,
                format_args!("{}: {e}", spec.program.display()),
            )
        })?;
        self.build.st().build = Some(handle);
        build_changed(&**self, true);
        self.bus.send(UiEvent::Process {
            pane: Pane::Build,
            running: true,
            code: None,
            killed: false,
            label: label.into(),
        });
        Ok(())
    }

    fn after_build(self: &Arc<Self>, ok: bool) {
        let pending = self.build.st().pending.take();
        match (pending, ok) {
            (None, _) => {}
            (Some(Pending::Run(mode)), true) => {
                if let Err(e) = self.run(mode) {
                    self.bus.notice("notice.runFailed", Some(e), None);
                }
            }
            (Some(Pending::Debug), true) => {
                if let Err(e) = self.debug_launch() {
                    self.bus.notice("notice.debugFailed", Some(e), None);
                }
            }
            (Some(Pending::SourceAccess), true) => match self.finish_source_access() {
                Ok(()) => self.bus.notice("notice.pluginInstalled", None, None),
                Err(e) => self.bus.notice("notice.pluginFailed", Some(e), None),
            },
            (Some(Pending::SourceAccess), false) => {
                self.bus.notice("notice.pluginFailed", None, None);
            }
            (Some(Pending::Run(_)), false) => {
                self.bus.notice("notice.playCancelled", None, None);
            }
            (Some(Pending::Debug), false) => {
                self.bus.notice("notice.debugCancelled", None, None);
            }
        }
    }

    // ---------------------------------------------------------------- play

    /// Empties every console when Play or Debug starts something: what they
    /// show from then on belongs to this launch. The problems are kept, each
    /// source clears its own when it starts.
    fn clear_consoles(&self) {
        for pane in Pane::ALL {
            self.bus.send(UiEvent::ClearPane { pane });
        }
    }

    /// Play (F5): build then launch; `build_first = false` for Ctrl+F5.
    pub fn play(self: &Arc<Self>, build_first: bool) -> Result<Outcome, String> {
        let _starting = self.build.starting.lock().expect("starting");
        let project = self.project().ok_or(errors::NO_PROJECT)?;
        let mode = self.run_mode().ok_or(errors::NOTHING_TO_RUN)?;
        if self.build.st().pending.is_some() {
            // Already building before a launch: a second Play changes nothing.
            return Ok(Outcome::Started);
        }
        if self.run_running() || self.debug_active() {
            if self.unreal().is_some() && self.focus_editor() {
                return Ok(Outcome::FocusedEditor);
            }
            if self.debug_active() {
                self.bus.notice("notice.debugSessionActive", None, None);
                return Ok(Outcome::Blocked);
            }
            return Err(errors::ALREADY_RUNNING.into());
        }
        if self.unreal().is_some() && self.editor_running() && mode == RunMode::Editor {
            // The editor is open (maybe started elsewhere): compile with Live
            // Coding if asked to build, then bring it to the front.
            if build_first {
                self.clear_consoles();
                let _ = self.live_coding();
            }
            self.focus_editor();
            return Ok(Outcome::FocusedEditor);
        }
        self.clear_consoles();
        if !build_first {
            self.run(mode)?;
            return Ok(Outcome::Started);
        }
        self.build_then(project.as_ref(), Pending::Run(mode))?;
        Ok(Outcome::Started)
    }

    /// Debug (module `debug`, Unreal): builds like Play, then starts the
    /// editor under the debug host (`debug_launch`).
    pub fn debug_play(self: &Arc<Self>) -> Result<Outcome, String> {
        let _starting = self.build.starting.lock().expect("starting");
        let project = self.unreal().ok_or(errors::DEBUG_UNREAL_ONLY)?;
        if !self.debug_enabled() {
            return Err(errors::DEBUG_MODULE_OFF.into());
        }
        let busy = self.build.st().pending.is_some();
        if busy || self.build_running() || self.run_running() || self.debug_active() {
            self.bus.notice("notice.debugBusy", None, None);
            return Ok(Outcome::Blocked);
        }
        if self.editor_running() {
            // Started elsewhere: two editors on one project fight over its
            // files. Attaching to it is the way.
            self.bus
                .notice("notice.debugEditorRunning", None, Some("debugAttach"));
            return Ok(Outcome::Blocked);
        }
        self.clear_consoles();
        self.build_then(project.as_ref(), Pending::Debug)?;
        Ok(Outcome::Started)
    }

    /// Builds the editor target (what Play runs) of the selected
    /// configuration, then starts `pending`.
    fn build_then(self: &Arc<Self>, project: &dyn Project, pending: Pending) -> Result<(), String> {
        let mut selection = self.selection().ok_or(errors::NO_SELECTION)?;
        if let Some(ue_project) = project.as_any().downcast_ref::<UnrealProject>() {
            // Play runs UnrealEditor(.exe -game): it needs the editor target.
            selection.target = ue_project.editor_target().to_string();
        }
        let spec = project
            .command(Action::Build, &selection)
            .map_err(|e| e.to_string())?;
        self.spawn_pending(spec, "build", pending)
    }

    /// Asks the plugin's build, then its installation.
    pub(super) fn build_source_access(self: &Arc<Self>, spec: CommandSpec) -> Result<(), String> {
        let _starting = self.build.starting.lock().expect("starting");
        if self.build_running() || self.build.st().pending.is_some() {
            return Err(errors::BUILD_RUNNING.into());
        }
        self.spawn_pending(spec, "plugin", Pending::SourceAccess)
    }

    fn spawn_pending(
        self: &Arc<Self>,
        spec: CommandSpec,
        label: &str,
        pending: Pending,
    ) -> Result<(), String> {
        self.build.st().pending = Some(pending);
        if let Err(e) = self.spawn_build(spec, label) {
            self.build.st().pending = None;
            return Err(e);
        }
        Ok(())
    }

    /// The command of Play / Run in `mode`: the provider's, with the launch
    /// arguments typed by the user.
    pub(super) fn run_spec(&self, mode: RunMode) -> Result<CommandSpec, String> {
        let project = self.project().ok_or(errors::NO_PROJECT)?;
        let selection = self.selection().ok_or(errors::NO_SELECTION)?;
        let spec = project
            .command(Action::Run { mode }, &selection)
            .map_err(|e| e.to_string())?;
        Ok(project.with_launch_args(spec, &split_args(&self.launch_args())))
    }

    /// Follows the log `spec` writes: the editor log through the editor
    /// tail (started if needed), a game's own `-abslog` file in the Run pane.
    pub(super) fn follow_run_log(self: &Arc<Self>, spec: &CommandSpec) {
        let Some(log) = spec.log_file.clone() else {
            return;
        };
        let unreal = self.unreal();
        let ue_project = unreal
            .as_ref()
            .and_then(|p| p.as_any().downcast_ref::<UnrealProject>());
        match ue_project {
            Some(ue_project) if log == ue_project.log_file() => {
                // Followed by the editor tail; make sure it runs.
                if self.build.st().editor_tail.is_none() {
                    self.start_editor_tail(ue_project);
                }
            }
            _ => {
                // Our own -abslog file: start fresh.
                let _ = std::fs::remove_file(&log);
                let flag = self.start_log_tail(log, Pane::Run, ProblemSource::Run, true, false);
                if let Some(old) = self.build.st().run_tail.replace(flag) {
                    old.store(false, Ordering::Relaxed);
                }
            }
        }
    }

    fn run(self: &Arc<Self>, mode: RunMode) -> Result<(), String> {
        let spec = self.run_spec(mode)?;
        self.clear_problems(ProblemSource::Run);
        self.bus.send(UiEvent::ClearPane { pane: Pane::Run });
        self.bus.lines(
            Pane::Run,
            vec![Line::new(format!("> {}", spec.display()), 'c')],
        );
        self.follow_run_log(&spec);

        let me = self.clone();
        let cwd = spec.cwd.clone();
        let is_unreal = self.unreal().is_some();
        // .NET unhandled exception: the message line, then "   at ..." frames.
        let crash: Mutex<Option<u64>> = Mutex::new(None);
        let handle = fennec_runner::spawn(&spec, move |e| match e {
            ProcessEvent::Line { text, stream } => {
                let mut line = Line::new(text, if stream == Stream::Stderr { 'w' } else { 'l' });
                let mut crash = crash.lock().expect("crash");
                if line.t.starts_with("Unhandled exception.")
                    || line.t.starts_with("Unhandled Exception:")
                {
                    let d = Diagnostic::new(Severity::Crash, line.t.clone());
                    line.l = 'f';
                    let id = me.add_problem(ProblemSource::Run, d, Some(&cwd));
                    line.p = Some(id);
                    *crash = Some(id);
                } else if let Some(id) = *crash {
                    let frame = line.t.trim_start();
                    if frame.starts_with("at ") || frame.starts_with("---") {
                        me.add_detail(id, frame.to_string());
                        line.p = Some(id);
                        line.l = 'f';
                    }
                }
                me.bus.lines(Pane::Run, vec![line]);
            }
            ProcessEvent::Exited { code, killed } => {
                me.bus.info(
                    Pane::Run,
                    format!(
                        "Exited with code {}",
                        code.map_or("-".into(), |c| c.to_string())
                    ),
                );
                me.bus.send(UiEvent::Process {
                    pane: Pane::Run,
                    running: false,
                    code,
                    killed,
                    label: "run".into(),
                });
                // Report a bad exit only when nothing explained it already.
                let explained = crash.lock().expect("crash").is_some();
                if !killed && !explained && code.is_some_and(|c| c != 0) {
                    let (severity, what) = if is_unreal {
                        (Severity::Crash, "The editor exited unexpectedly")
                    } else {
                        (Severity::Error, "The program exited with an error")
                    };
                    let d = Diagnostic::new(
                        severity,
                        format!("{what} (exit code {})", code.unwrap_or_default()),
                    );
                    me.add_problem(ProblemSource::Run, d, None);
                }
                run_changed(&*me, false);
                // Let the tail read the last lines, then stop it.
                let tail = me.build.st().run_tail.take();
                if let Some(flag) = tail {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(2));
                        flag.store(false, Ordering::Relaxed);
                    });
                }
            }
        })
        .map_err(|e| {
            errors::with(
                errors::CANNOT_START,
                format_args!("{}: {e}", spec.program.display()),
            )
        })?;
        self.build.st().run = Some(handle);
        run_changed(&**self, true);
        self.bus.send(UiEvent::Process {
            pane: Pane::Run,
            running: true,
            code: None,
            killed: false,
            label: "run".into(),
        });
        Ok(())
    }

    /// Stop (Shift+F5): the build, the Play / Run, and the debug session
    /// (a launched editor killed, an attached process detached from).
    pub fn stop(&self) {
        {
            let mut s = self.build.st();
            s.pending = None;
            for h in [s.build.as_ref(), s.run.as_ref()].into_iter().flatten() {
                h.kill();
            }
        }
        self.debug_stop();
    }

    // ---------------------------------------------------------- editor log

    pub(super) fn start_editor_tail(self: &Arc<Self>, project: &UnrealProject) {
        let log = project.log_file();
        // Replay only if a session is running (or unknown): only the current
        // session is shown.
        let from_start = project.editor_running() != Some(false);
        // A replayed backlog belongs to a session that was already running.
        let flag = self.start_log_tail(
            log,
            Pane::Editor,
            ProblemSource::Editor,
            from_start,
            from_start,
        );
        if let Some(old) = self.build.st().editor_tail.replace(flag) {
            old.store(false, Ordering::Relaxed);
        }
    }

    fn start_log_tail(
        self: &Arc<Self>,
        log: PathBuf,
        pane: Pane,
        source: ProblemSource,
        from_start: bool,
        silent_backlog: bool,
    ) -> Arc<AtomicBool> {
        let me = Arc::downgrade(self);
        let parser = Mutex::new(UnrealLogParser::new());
        let last_problem: Mutex<Option<u64>> = Mutex::new(None);
        // With `silent_backlog`, the first batch is the history of a session
        // that was already running: shown, but without alerts. Any later
        // session (log recreated) alerts normally.
        let replaying = AtomicBool::new(silent_backlog);
        let root = self.project_root();
        spawn_tail(
            log,
            from_start,
            self.build.editor_running.clone(),
            move |event| {
                let Some(me) = me.upgrade() else { return };
                match event {
                    TailEvent::SessionStarted { replay } => {
                        *parser.lock().expect("parser") = UnrealLogParser::new();
                        me.clear_problems(source);
                        if !replay {
                            replaying.store(false, Ordering::Relaxed);
                        }
                        if !replay {
                            me.bus.send(UiEvent::ClearPane { pane });
                        }
                    }
                    TailEvent::Lines(lines) => {
                        let alert = !replaying.swap(false, Ordering::Relaxed);
                        let mut out = Vec::with_capacity(lines.len());
                        let mut p = parser.lock().expect("parser");
                        for raw in lines {
                            // Not in a replayed backlog: those compiles are over.
                            if alert
                                && source == ProblemSource::Editor
                                && let Some(step) = parse_live_coding_line(&raw)
                            {
                                me.on_live_coding_step(step);
                            }
                            let ev = p.feed(&raw);
                            let mut line = Line::new(raw, level_of(ev.entry.verbosity));
                            line.c = ev.entry.category;
                            match ev.problem {
                                Some(BuildEvent::New(d)) => {
                                    line.l = level_of_severity(d.severity);
                                    let id = me.record_problem(source, d, root.as_deref(), alert);
                                    *last_problem.lock().expect("last") = Some(id);
                                    line.p = Some(id);
                                }
                                Some(BuildEvent::Detail(s)) => {
                                    if let Some(id) = *last_problem.lock().expect("last") {
                                        me.add_detail(id, s);
                                        line.p = Some(id);
                                        line.l = 'f';
                                    }
                                }
                                None => {}
                            }
                            out.push(line);
                        }
                        me.bus.lines(pane, out);
                    }
                }
            },
        )
    }

    /// Watches whether the project's editor runs and is reachable.
    pub(super) fn start_monitor(self: &Arc<Self>, project: &UnrealProject, root: PathBuf) {
        let (uproject, log) = (project.info().file.clone(), project.log_file());
        let flag = Arc::new(AtomicBool::new(true));
        self.build.st().monitor = Some(flag.clone());
        let me = Arc::downgrade(self);
        std::thread::spawn(move || {
            let mut last = None;
            while flag.load(Ordering::Relaxed) {
                let Some(me) = me.upgrade() else { return };
                if me.debug_paused() {
                    // Frozen in the debugger: it answers nothing, but it is
                    // neither gone nor hung. Its last state stands.
                    drop(me);
                    std::thread::sleep(monitor_interval(true));
                    continue;
                }
                // Retried here behind the core's back-off if discovery failed.
                let remote = me.core.remote();
                let connected = remote
                    .as_ref()
                    .is_some_and(|r| r.node_for_project(&root).is_some());
                let discovery_error = if remote.is_none() {
                    me.core.discovery_error()
                } else {
                    None
                };
                let running = editor_running(&uproject, &log).unwrap_or(connected);
                me.build.editor_running.store(running, Ordering::Relaxed);
                me.check_live_coding(running);
                let ours = me.run_running() || me.debug_launched();
                let now = (running, running && !ours, connected, discovery_error);
                if last.as_ref() != Some(&now) {
                    me.bus.send(UiEvent::EditorSession {
                        running: now.0,
                        external: now.1,
                        connected: now.2,
                        discovery_error: now.3.clone(),
                    });
                    last = Some(now);
                }
                drop(me);
                std::thread::sleep(monitor_interval(running));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_monitor_slows_down_without_an_editor() {
        assert_eq!(monitor_interval(true), Duration::from_secs(2));
        assert_eq!(monitor_interval(false), Duration::from_secs(4));
    }
}

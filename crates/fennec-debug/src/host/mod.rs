//! `fennec.exe debug-host` (ADR-0012): DbgEng behind DAP on stdin/stdout.
//!
//! Two threads. The reader parses requests from stdin and hands them over a
//! channel; when the target runs it also wakes the engine thread with
//! `SetInterrupt` (exit interrupt: `WaitForEvent` returns, the target keeps
//! running). The engine thread owns DbgEng: it waits for events while the
//! target runs and answers requests. Requests that need the target stopped
//! (`setBreakpoints`, `disconnect`, `terminate`) are kept until a break-in
//! the engine thread asks for stops it; the target then goes on unless the
//! request was `pause`.

mod engine;
mod model;
mod natvis;
mod stdio;

use crate::dap::{self, Out, Request};
use crate::exceptions::{self, BreakCause};
use crate::launch::{self, LaunchArgs};
use crate::paths::{self, Match};
use crate::values;
use engine::{Engine, Interrupter, Wait};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::BufReader;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use engine::{dbgeng_candidates, pick_dbgeng};

/// How long `WaitForEvent` waits before the engine thread looks at its
/// channel anyway (a safety net behind `SetInterrupt`).
const WAIT_SLICE_MS: u32 = 200;
/// How long a new process or an attach may take to reach its first stop.
const START_TIMEOUT: Duration = Duration::from_secs(60);
/// Frames walked for `stackTrace`.
const MAX_FRAMES: usize = 512;
/// Lines looked at after a breakpoint's line for the next one with code
/// (a blank line, a comment, an opening brace).
const NEXT_CODE_LINES: u32 = 40;

/// Runs the host on the process's stdin/stdout until the client
/// disconnects or stdin ends; the exit code.
pub fn run() -> i32 {
    let (input, output) = match stdio::take() {
        Ok(handles) => handles,
        Err(e) => {
            log::error!("debug host: no stdin/stdout: {e}");
            return 2;
        }
    };
    log::info!("debug host: started (pid {})", std::process::id());
    let out = Arc::new(Out::new(Box::new(output)));
    let shared = Arc::new(Shared::default());
    let (tx, rx) = mpsc::channel();
    let reader_shared = shared.clone();
    let spawned = std::thread::Builder::new()
        .name("debug-host-reader".into())
        .spawn(move || read_requests(BufReader::new(input), tx, &reader_shared));
    if let Err(e) = spawned {
        log::error!("debug host: cannot start the reader: {e}");
        return 2;
    }
    let mut host = Host::new(out, rx, shared);
    host.run();
    log::info!("debug host: ended");
    0
}

/// What the reader hands to the engine thread.
enum Incoming {
    Request(Request),
    /// A message that is not a request: answered with an error when it has
    /// a `seq`.
    Invalid(Option<i64>, String),
    /// stdin ended.
    End,
}

/// What the two threads share.
#[derive(Default)]
struct Shared {
    /// The engine thread is (or is about to be) in `WaitForEvent` with the
    /// target running.
    running: AtomicBool,
    interrupter: Mutex<Option<Interrupter>>,
}

impl Shared {
    fn wake(&self) {
        if self.running.load(Ordering::SeqCst)
            && let Some(i) = self
                .interrupter
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .as_ref()
        {
            i.interrupt(false);
        }
    }
}

fn read_requests(mut input: BufReader<std::fs::File>, tx: mpsc::Sender<Incoming>, shared: &Shared) {
    loop {
        let incoming = match dap::read_message(&mut input) {
            Ok(Some(message)) => match Request::parse(&message) {
                Ok(request) => Incoming::Request(request),
                Err((seq, why)) => Incoming::Invalid(seq, why),
            },
            Ok(None) => Incoming::End,
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
                log::warn!("debug host: bad message: {e}");
                continue;
            }
            Err(e) => {
                log::warn!("debug host: stdin: {e}");
                Incoming::End
            }
        };
        let end = matches!(incoming, Incoming::End);
        if tx.send(incoming).is_err() {
            return;
        }
        shared.wake();
        if end {
            return;
        }
    }
}

/// Where the debuggee is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// No `launch` or `attach` yet.
    None,
    /// Stopped at the start, before `configurationDone`.
    Starting,
    Stopped,
    Running,
    /// Exited, terminated or detached.
    Ended,
}

/// A step under way, to name the stop it ends with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Over,
    Into,
    Out,
}

/// One source breakpoint.
struct Breakpoint {
    id: i64,
    /// As the client gave it.
    path: String,
    line: u32,
    /// The line DbgEng bound it to (the next line with code).
    bound_line: Option<u32>,
    /// Engine breakpoints placed for it, with their module.
    placed: Vec<(u64, u32)>,
    /// Image stems of the modules the file can be compiled into
    /// (`source.adapterData.modules`); empty: any module.
    modules: Vec<String>,
}

impl Breakpoint {
    fn to_json(&self) -> Value {
        let mut bp = json!({
            "id": self.id,
            "verified": !self.placed.is_empty(),
            "line": self.bound_line.unwrap_or(self.line),
            "source": {"path": self.path},
        });
        if self.placed.is_empty() {
            bp["message"] = json!("Not bound yet: no loaded module has code at this line");
        }
        bp
    }
}

/// Why the target is stopped, as the `stopped` event tells it.
struct Stop {
    reason: &'static str,
    description: Option<String>,
    text: Option<String>,
    hit: Vec<i64>,
}

impl Stop {
    fn new(reason: &'static str) -> Self {
        Stop {
            reason,
            description: None,
            text: None,
            hit: Vec::new(),
        }
    }
}

struct Host {
    out: Arc<Out>,
    rx: Receiver<Incoming>,
    shared: Arc<Shared>,
    engine: Option<Engine>,
    target: Target,
    /// Started by `launch` (killed at the end) rather than attached.
    launched: bool,
    /// Breakpoints by normalized source path.
    breakpoints: HashMap<String, Vec<Breakpoint>>,
    next_breakpoint: i64,
    step: Option<Step>,
    /// The thread of the last step.
    step_thread: Option<u32>,
    pause_requested: bool,
    breakin_requested: bool,
    /// Requests kept until the target stops.
    deferred: VecDeque<Request>,
    /// Folders of the loaded modules, in load order.
    symbol_folders: Vec<String>,
    /// `srv*<cache>*<server>` when the Microsoft symbol server is on.
    symbol_server: Option<String>,
    /// Stop at an Unreal `ensure`'s debug break (`stopOnEnsure`); off: go
    /// on after it.
    stop_on_ensure: bool,
    /// `.natvis` files to load once the process exists.
    natvis: Vec<String>,
    /// Frame ids and variables references (expandable values, read
    /// through the data model) of the current stop.
    frames: Vec<(u32, u32)>,
    var_refs: Vec<model::Node>,
    /// Threads at the last stop, for `threads` while running.
    threads: Vec<(u32, u32)>,
    /// stdin ended (its `disconnect` is queued or done).
    input_ended: bool,
    quit: bool,
}

impl Host {
    fn new(out: Arc<Out>, rx: Receiver<Incoming>, shared: Arc<Shared>) -> Self {
        Host {
            out,
            rx,
            shared,
            engine: None,
            target: Target::None,
            launched: false,
            breakpoints: HashMap::new(),
            next_breakpoint: 1,
            step: None,
            step_thread: None,
            pause_requested: false,
            breakin_requested: false,
            deferred: VecDeque::new(),
            symbol_folders: Vec::new(),
            symbol_server: None,
            stop_on_ensure: true,
            natvis: Vec::new(),
            frames: Vec::new(),
            var_refs: Vec::new(),
            threads: Vec::new(),
            input_ended: false,
            quit: false,
        }
    }

    fn run(&mut self) {
        while !self.quit {
            if self.target == Target::Running {
                self.run_slice();
            } else {
                match self.rx.recv() {
                    Ok(incoming) => self.incoming(incoming),
                    Err(_) => self.incoming(Incoming::End),
                }
            }
        }
    }

    fn incoming(&mut self, incoming: Incoming) {
        match incoming {
            Incoming::Request(request) => self.request(request),
            Incoming::Invalid(Some(seq), why) => self.out.respond(seq, "", Err(why)),
            Incoming::Invalid(None, why) => log::warn!("debug host: {why}"),
            Incoming::End if self.input_ended && self.target == Target::Running => {}
            Incoming::End if self.target == Target::Running => {
                // Detaching or killing needs the target stopped: as if the
                // client had sent `disconnect`.
                log::info!("debug host: stdin closed");
                self.input_ended = true;
                self.deferred.push_back(Request {
                    seq: 0,
                    command: "disconnect".into(),
                    arguments: json!({}),
                });
            }
            Incoming::End => {
                log::info!("debug host: stdin closed");
                self.input_ended = true;
                self.end_session(self.launched);
                self.quit = true;
            }
        }
    }

    // ------------------------------------------------------------ running

    /// One wait while the target runs, then whatever came in.
    fn run_slice(&mut self) {
        loop {
            match self.rx.try_recv() {
                Ok(incoming) => {
                    self.incoming(incoming);
                    if self.target != Target::Running || self.quit {
                        return;
                    }
                }
                Err(TryRecvError::Empty) => break,
                // Once the end is queued, the target is waited on as usual so
                // the break-in for its `disconnect` happens.
                Err(TryRecvError::Disconnected) if self.input_ended => break,
                Err(TryRecvError::Disconnected) => {
                    self.incoming(Incoming::End);
                    if self.target != Target::Running || self.quit {
                        return;
                    }
                    break;
                }
            }
        }
        let Some(engine) = &self.engine else {
            self.target = Target::Ended;
            return;
        };
        if (!self.deferred.is_empty() || self.pause_requested) && !self.breakin_requested {
            self.breakin_requested = true;
            engine.break_in();
        }
        self.shared.running.store(true, Ordering::SeqCst);
        let wait = engine.wait(WAIT_SLICE_MS);
        self.shared.running.store(false, Ordering::SeqCst);
        let exit_code = engine.log().exit_code;
        match (wait, exit_code) {
            (Wait::Running, None) => {}
            (Wait::Gone, _) | (_, Some(_)) => self.exited(exit_code),
            (Wait::Break, None) => self.on_break(),
        }
    }

    /// The target stopped: says why, or goes on when the stop was only for
    /// the host (a module to bind breakpoints in, a break-in for a request).
    fn on_break(&mut self) {
        let (hits, exception, modules) = {
            let Some(engine) = &self.engine else { return };
            let mut log = engine.log();
            (
                std::mem::take(&mut log.breakpoints),
                log.exception.take(),
                std::mem::take(&mut log.modules),
            )
        };
        self.modules_loaded(&modules);
        self.breakin_requested = false;
        let mut stop = None;
        // Our break-in, for a request, dropped the step: DbgEng cannot take
        // it up again, so say where the target is rather than let it run.
        let mut step_lost = false;
        let hit: Vec<i64> = hits.iter().filter_map(|&id| self.dap_id(id)).collect();
        if !hit.is_empty() {
            stop = Some(Stop {
                hit,
                ..Stop::new("breakpoint")
            });
        } else if let Some(ex) = exception {
            if exceptions::is_breakpoint(ex.code) {
                if self.is_breakin() {
                    // Ours (or a stray one): a pause, or nothing to say.
                    step_lost = self.step.is_some() && !self.ending();
                } else if !self.stop_on_ensure && self.is_ensure() {
                    log::info!("debug host: ensure, going on (stopOnEnsure off)");
                    self.out.event(
                        "output",
                        json!({"category": "console",
                               "output": "Ensure failed: going on (stop at ensures is off)\n"}),
                    );
                } else {
                    stop = Some(Stop {
                        description: Some("Debug break".into()),
                        text: Some(exceptions::describe(ex.code)),
                        ..Stop::new("exception")
                    });
                }
            } else if !ex.first_chance {
                stop = Some(Stop {
                    description: Some(exceptions::describe(ex.code)),
                    text: Some(format!(
                        "{} at 0x{:X} (second chance)",
                        exceptions::describe(ex.code),
                        ex.address
                    )),
                    ..Stop::new("exception")
                });
            }
        } else if self.step.is_some() {
            // No event: the step is done.
            stop = Some(Stop::new("step"));
        }
        if stop.is_none() && (self.pause_requested || step_lost) {
            stop = Some(Stop::new("pause"));
            if !(step_lost && self.select_step_thread()) {
                self.select_main_thread();
            }
        }
        self.step = None;
        self.pause_requested = false;
        let silent = stop.is_none();
        self.target = Target::Stopped;
        if let Some(stop) = stop {
            self.report_stop(stop);
        }
        while let Some(request) = self.deferred.pop_front() {
            self.request(request);
        }
        if silent
            && self.target == Target::Stopped
            && let Err(e) = self.resume(|e| e.go(), None, false)
        {
            log::warn!("debug host: cannot go on: {e}");
        }
    }

    /// A stop on a break-in thread, not in the program's code.
    fn is_breakin(&self) -> bool {
        self.engine.as_ref().is_some_and(Engine::on_breakin_thread)
    }

    /// A request that ends the session waits for the target to stop.
    fn ending(&self) -> bool {
        self.deferred
            .iter()
            .any(|r| matches!(r.command.as_str(), "disconnect" | "terminate"))
    }

    /// Back to the thread that was stepping; false if it is gone.
    fn select_step_thread(&self) -> bool {
        match (&self.engine, self.step_thread) {
            (Some(engine), Some(thread)) => engine.select_thread(thread).is_ok(),
            _ => false,
        }
    }

    /// A debug break of an Unreal `ensure`: told by the assertion function
    /// called just before the break, or by the frames' names for an engine
    /// that has none (see [`exceptions::is_ensure_break`]).
    fn is_ensure(&self) -> bool {
        let Some(engine) = &self.engine else {
            return false;
        };
        let frames = engine.stack(2);
        let names: Vec<String> = frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let at = if i == 0 {
                    f.instruction
                } else {
                    f.instruction.saturating_sub(1)
                };
                engine.name_at(at).map(|(n, _)| n).unwrap_or_default()
            })
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let cause = frames
            .first()
            .and_then(|f| engine.last_return(f.instruction))
            .and_then(|address| engine.break_cause(address))
            .or_else(|| {
                // `UE_DEBUG_BREAK` (a Fatal log) not inlined: its break is
                // alone in a lambda, the call is in the function around it.
                let [top, caller, ..] = names[..] else {
                    return None;
                };
                exceptions::is_own_lambda(top, caller)
                    .then(|| engine.break_cause(frames[1].instruction))?
            });
        match cause {
            Some(cause) => cause == BreakCause::Ensure,
            None => exceptions::is_ensure_break(&names),
        }
    }

    /// A pause shows the first thread (the main one), not the break-in
    /// thread.
    fn select_main_thread(&self) {
        if let Some(engine) = &self.engine
            && let Some(&(_, sys)) = engine.threads().first()
        {
            let _ = engine.select_thread(sys);
        }
    }

    fn report_stop(&mut self, stop: Stop) {
        self.clear_stop_state();
        let Some(engine) = &self.engine else { return };
        self.threads = engine.threads();
        let thread = engine.current_thread().unwrap_or(0);
        let mut body = json!({
            "reason": stop.reason,
            "threadId": thread,
            "allThreadsStopped": true,
        });
        if let Some(d) = stop.description {
            body["description"] = json!(d);
        }
        if let Some(t) = stop.text {
            body["text"] = json!(t);
        }
        if !stop.hit.is_empty() {
            body["hitBreakpointIds"] = json!(stop.hit);
        }
        log::info!("debug host: stopped ({})", stop.reason);
        self.out.event("stopped", body);
    }

    fn clear_stop_state(&mut self) {
        self.frames.clear();
        self.var_refs.clear();
    }

    /// Lets the target run: `action` sets how (go, a step). `announce`: a
    /// `continued` event, for what the client asked (not for the host's own
    /// silent resumes), so its running state follows one event.
    fn resume(
        &mut self,
        action: impl FnOnce(&Engine) -> Result<(), String>,
        step: Option<Step>,
        announce: bool,
    ) -> Result<(), String> {
        let Some(engine) = &self.engine else {
            return Err("no process".into());
        };
        // Not during a step: going on after a module load would end it.
        // Modules loaded meanwhile are bound at the next stop.
        engine.log().break_on_load = step.is_none() && self.has_unbound();
        action(engine)?;
        self.clear_stop_state();
        self.step = step;
        self.target = Target::Running;
        if announce {
            self.out.event(
                "continued",
                json!({"threadId": 0, "allThreadsContinued": true}),
            );
        }
        Ok(())
    }

    fn exited(&mut self, exit_code: Option<u32>) {
        log::info!("debug host: the process ended ({exit_code:?})");
        if let Some(engine) = &self.engine {
            engine.end();
        }
        self.target = Target::Ended;
        self.clear_stop_state();
        self.out.event(
            "exited",
            json!({"exitCode": exit_code.map_or(-1, |c| c as i32 as i64)}),
        );
        self.out.event("terminated", Value::Null);
    }

    /// Kills (`terminate`) or detaches from the process, if there is one.
    fn end_session(&mut self, terminate: bool) {
        if let Some(engine) = &self.engine
            && matches!(
                self.target,
                Target::Starting | Target::Stopped | Target::Running
            )
        {
            if terminate {
                log::info!("debug host: terminating the process");
                engine.terminate();
            } else {
                log::info!("debug host: detaching");
                engine.detach();
            }
        }
        self.target = Target::Ended;
        self.clear_stop_state();
    }

    // ------------------------------------------------------------ requests

    fn request(&mut self, request: Request) {
        let running = self.target == Target::Running;
        if running
            && matches!(
                request.command.as_str(),
                "setBreakpoints" | "disconnect" | "terminate"
            )
        {
            // Answered once the break-in has stopped the target.
            self.deferred.push_back(request);
            return;
        }
        let result = match request.command.as_str() {
            "initialize" => Ok(capabilities()),
            "launch" => self.launch(&request),
            "attach" => self.attach(&request),
            "setBreakpoints" => self.set_breakpoints(&request),
            "configurationDone" => self.configuration_done(),
            "threads" => Ok(self.threads_body()),
            "continue" => self.continue_(),
            "pause" => self.pause(),
            "next" => self.step(&request, Step::Over),
            "stepIn" => self.step(&request, Step::Into),
            "stepOut" => self.step(&request, Step::Out),
            "stackTrace" => self.stack_trace(&request),
            "scopes" => self.scopes(&request),
            "variables" => self.variables(&request),
            "disconnect" => self.disconnect(&request),
            "terminate" => self.terminate(),
            other => Err(format!("unsupported request: {other}")),
        };
        self.out.respond(request.seq, &request.command, result);
        if request.command == "disconnect" {
            self.quit = true;
        }
        if request.command == "terminate" && self.target == Target::Ended {
            self.out.event("terminated", Value::Null);
        }
    }

    fn engine(&self) -> Result<&Engine, String> {
        self.engine.as_ref().ok_or_else(|| "no process".to_string())
    }

    fn stopped(&self) -> Result<&Engine, String> {
        match self.target {
            Target::Starting | Target::Stopped => self.engine(),
            Target::Running => Err("the process is running".into()),
            Target::None | Target::Ended => Err("no process".into()),
        }
    }

    /// Loads DbgEng (once per host) and reads the symbol settings.
    fn prepare(&mut self, request: &Request) -> Result<(), String> {
        if self.target != Target::None {
            return Err("a process is already being debugged".into());
        }
        if self.engine.is_none() {
            let engine = Engine::load(self.out.clone())?;
            *self
                .shared
                .interrupter
                .lock()
                .unwrap_or_else(|p| p.into_inner()) = Some(engine.interrupter());
            self.engine = Some(engine);
        }
        self.stop_on_ensure = request.bool_arg("stopOnEnsure") != Some(false);
        self.natvis = request
            .arguments
            .get("natvis")
            .and_then(Value::as_array)
            .map(|files| {
                files
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if request.bool_arg("msSymbolServer") == Some(true) {
            let cache = request
                .str_arg("symbolCache")
                .map(str::to_string)
                .or_else(default_symbol_cache)
                .unwrap_or_else(|| "symbols".into());
            self.symbol_server = Some(format!(
                "srv*{cache}*https://msdl.microsoft.com/download/symbols"
            ));
        }
        self.update_symbol_path();
        Ok(())
    }

    fn launch(&mut self, request: &Request) -> Result<Value, String> {
        let args = LaunchArgs::parse(&request.arguments)?;
        self.prepare(request)?;
        if let Some(folder) = paths::folder_of(&args.program) {
            self.add_symbol_folder(&folder);
        }
        let command_line = launch::command_line(&args.program, &args.args);
        // DbgEng does not implement the environment block of
        // `CreateProcess2`: the process inherits the host's, and the host
        // exists for this one session.
        for (name, value) in &args.env {
            // SAFETY: the only other thread, the reader, never reads the
            // environment.
            unsafe {
                match value {
                    Some(value) => std::env::set_var(name, value),
                    None => std::env::remove_var(name),
                }
            }
        }
        log::info!("debug host: launching {command_line}");
        self.engine()?
            .create_process(&command_line, args.cwd.as_deref())?;
        self.launched = true;
        self.start()?;
        Ok(Value::Null)
    }

    fn attach(&mut self, request: &Request) -> Result<Value, String> {
        let pid = request
            .i64_arg("processId")
            .and_then(|p| u32::try_from(p).ok())
            .ok_or("attach: `processId` is missing")?;
        self.prepare(request)?;
        log::info!("debug host: attaching to {pid}");
        self.engine()?.attach(pid)?;
        self.launched = false;
        self.start()?;
        // Never kill what Fennec did not start, even if the host dies.
        self.engine()?.detach_on_exit()?;
        Ok(Value::Null)
    }

    /// Waits for the first stop of a new or attached process, binds the
    /// breakpoints, and says `initialized`.
    fn start(&mut self) -> Result<(), String> {
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            let engine = self.engine()?;
            match engine.wait(WAIT_SLICE_MS) {
                Wait::Break => break,
                Wait::Gone => {
                    self.target = Target::Ended;
                    return Err("the process ended before it could be debugged".into());
                }
                Wait::Running if Instant::now() > deadline => {
                    engine.terminate();
                    self.target = Target::Ended;
                    return Err("the process did not stop at its start".into());
                }
                Wait::Running => {}
            }
        }
        let modules = {
            let engine = self.engine()?;
            let mut log = engine.log();
            log.breakpoints.clear();
            log.exception = None;
            std::mem::take(&mut log.modules)
        };
        self.target = Target::Starting;
        if let Some(pid) = self.engine()?.process_id() {
            self.out.event(
                "process",
                json!({"name": "debuggee", "systemProcessId": pid,
                       "startMethod": if self.launched { "launch" } else { "attach" }}),
            );
        }
        self.load_natvis();
        self.modules_loaded(&modules);
        self.out.event("initialized", Value::Null);
        Ok(())
    }

    /// Loads the `.natvis` files of `launch` / `attach`; one that fails is
    /// told on the console, and the session goes on without it. So is an
    /// `Unreal.natvis` loaded without Fennec's entries.
    fn load_natvis(&self) {
        let Some(engine) = &self.engine else { return };
        for path in &self.natvis {
            let problem = match engine.load_natvis(path) {
                Ok(None) => continue,
                Ok(Some(why)) => format!(
                    "{path} could not be adapted to the debugger ({why}): \
                     Unreal names and containers may show wrong values"
                ),
                Err(said) => format!("Cannot load {path}: {said}"),
            };
            log::warn!("debug host: {problem}");
            self.out.event(
                "output",
                json!({"category": "important", "output": format!("{problem}\n")}),
            );
        }
    }

    fn configuration_done(&mut self) -> Result<Value, String> {
        if self.target == Target::Starting {
            self.target = Target::Stopped;
            self.resume(|e| e.go(), None, false)?;
        }
        Ok(Value::Null)
    }

    fn continue_(&mut self) -> Result<Value, String> {
        match self.target {
            Target::Running => {}
            Target::Starting | Target::Stopped => self.resume(|e| e.go(), None, true)?,
            Target::None | Target::Ended => return Err("no process".into()),
        }
        Ok(json!({"allThreadsContinued": true}))
    }

    fn pause(&mut self) -> Result<Value, String> {
        match self.target {
            Target::Running => self.pause_requested = true,
            Target::Starting | Target::Stopped => {}
            Target::None | Target::Ended => return Err("no process".into()),
        }
        Ok(Value::Null)
    }

    fn step(&mut self, request: &Request, step: Step) -> Result<Value, String> {
        let engine = self.stopped()?;
        if let Some(thread) = request
            .i64_arg("threadId")
            .and_then(|t| u32::try_from(t).ok())
        {
            engine.select_thread(thread)?;
        }
        self.step_thread = engine.current_thread();
        if self.target == Target::Starting {
            self.target = Target::Stopped;
        }
        self.resume(
            |e| match step {
                Step::Over => e.step_over(),
                Step::Into => e.step_into(),
                Step::Out => e.step_out(),
            },
            Some(step),
            true,
        )?;
        Ok(Value::Null)
    }

    fn disconnect(&mut self, request: &Request) -> Result<Value, String> {
        let asked = request.bool_arg("terminateDebuggee");
        self.end_session(crate::attach::kills_debuggee(self.launched, asked));
        Ok(Value::Null)
    }

    /// Kills a launched debuggee; an attached one is only detached from.
    fn terminate(&mut self) -> Result<Value, String> {
        self.end_session(crate::attach::kills_debuggee(self.launched, Some(true)));
        Ok(Value::Null)
    }

    fn threads_body(&mut self) -> Value {
        if self.target != Target::Running
            && let Some(engine) = &self.engine
        {
            self.threads = engine.threads();
        }
        let threads: Vec<Value> = match self.target {
            Target::None | Target::Ended => Vec::new(),
            _ => self
                .threads
                .iter()
                .map(|&(_, sys)| json!({"id": sys, "name": format!("Thread {sys}")}))
                .collect(),
        };
        json!({ "threads": threads })
    }

    // --------------------------------------------------------- breakpoints

    fn set_breakpoints(&mut self, request: &Request) -> Result<Value, String> {
        let path = request
            .arguments
            .pointer("/source/path")
            .and_then(Value::as_str)
            .ok_or("setBreakpoints: `source.path` is missing")?
            .to_string();
        let lines: Vec<u32> = match request.arguments.get("breakpoints") {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|b| b.get("line").and_then(Value::as_u64))
                .filter_map(|l| u32::try_from(l).ok())
                .collect(),
            _ => request
                .arguments
                .get("lines")
                .and_then(Value::as_array)
                .map(|l| {
                    l.iter()
                        .filter_map(Value::as_u64)
                        .filter_map(|l| u32::try_from(l).ok())
                        .collect()
                })
                .unwrap_or_default(),
        };
        let modules: Vec<String> = request
            .arguments
            .pointer("/source/adapterData/modules")
            .and_then(Value::as_array)
            .map(|m| {
                m.iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        let key = paths::normalize(&path);
        // Replaces every breakpoint of the file.
        if let Some(old) = self.breakpoints.remove(&key)
            && let Some(engine) = &self.engine
        {
            for (_, id) in old.iter().flat_map(|b| &b.placed) {
                engine.remove_breakpoint(*id);
            }
        }
        let mut list = Vec::new();
        for line in lines {
            let mut bp = Breakpoint {
                id: self.next_breakpoint,
                path: path.clone(),
                line,
                bound_line: None,
                placed: Vec::new(),
                modules: modules.clone(),
            };
            self.next_breakpoint += 1;
            if matches!(self.target, Target::Starting | Target::Stopped) {
                self.bind(&mut bp, None);
            }
            list.push(bp);
        }
        let body: Vec<Value> = list.iter().map(Breakpoint::to_json).collect();
        if !list.is_empty() {
            self.breakpoints.insert(key, list);
        }
        Ok(json!({ "breakpoints": body }))
    }

    /// Places `bp` in the loaded modules (only `module`, base and image,
    /// when given); true when it got a new place.
    ///
    /// With the breakpoint's module stems, only the modules they match are
    /// searched, one source line expression each: searching every module
    /// loads every PDB, and even one large PDB's whole line table
    /// (gigabytes and minutes for an Unreal editor).
    fn bind(&self, bp: &mut Breakpoint, module: Option<(u64, &str)>) -> bool {
        let Some(engine) = &self.engine else {
            return false;
        };
        let file = paths::backslashes(&bp.path);
        let mut candidates: Vec<(Match, u64, u64, u32)> = Vec::new();
        if bp.modules.is_empty() {
            for entry in engine.source_entries(&file, bp.line) {
                if module.is_some_and(|(m, _)| m != entry.module)
                    || bp.placed.iter().any(|(m, _)| *m == entry.module)
                {
                    continue;
                }
                let Some((pdb_file, line)) = engine.line_at(entry.offset) else {
                    continue;
                };
                let quality = paths::matches(&bp.path, &pdb_file);
                if quality != Match::None {
                    candidates.push((quality, entry.module, entry.offset, line));
                }
            }
        } else {
            let mut modules = match module {
                Some((base, image)) => vec![(base, image.to_string())],
                None => engine.modules(),
            };
            modules.retain(|(base, image)| {
                paths::image_matches(image, &bp.modules)
                    && !bp.placed.iter().any(|(m, _)| m == base)
            });
            for (base, _) in &modules {
                let Some(name) = engine.module_name(*base) else {
                    continue;
                };
                if let Some((offset, pdb_file, line)) =
                    line_with_code(engine, &name, &file, bp.line)
                {
                    let quality = paths::matches(&bp.path, &pdb_file);
                    if quality != Match::None {
                        candidates.push((quality, *base, offset, line));
                    }
                }
            }
        }
        // An exact path wins over the same file under another root.
        let best = candidates.iter().map(|c| c.0).max();
        let mut added = false;
        for (quality, module, offset, line) in candidates {
            if Some(quality) != best || bp.placed.iter().any(|(m, _)| *m == module) {
                continue;
            }
            match engine.add_breakpoint(offset) {
                Ok(id) => {
                    bp.placed.push((module, id));
                    bp.bound_line.get_or_insert(line);
                    added = true;
                }
                Err(e) => log::warn!("debug host: breakpoint {}:{}: {e}", bp.path, bp.line),
            }
        }
        added
    }

    fn has_unbound(&self) -> bool {
        self.breakpoints
            .values()
            .flatten()
            .any(|b| b.placed.is_empty())
    }

    fn dap_id(&self, engine_id: u32) -> Option<i64> {
        self.breakpoints
            .values()
            .flatten()
            .find(|b| b.placed.iter().any(|(_, id)| *id == engine_id))
            .map(|b| b.id)
    }

    /// New modules: their folders join the symbol path, and unbound
    /// breakpoints are tried in them (a `breakpoint` event for each one
    /// bound).
    fn modules_loaded(&mut self, modules: &[(u64, String)]) {
        let before = self.symbol_folders.len();
        for (_, image) in modules {
            if let Some(folder) = paths::folder_of(image)
                && !self
                    .symbol_folders
                    .iter()
                    .any(|f| f.eq_ignore_ascii_case(&folder))
            {
                self.symbol_folders.push(folder);
            }
        }
        if self.symbol_folders.len() != before {
            self.update_symbol_path();
        }
        if modules.is_empty() || !self.has_unbound() {
            return;
        }
        let mut breakpoints = std::mem::take(&mut self.breakpoints);
        let first = self.target == Target::Starting;
        for bp in breakpoints.values_mut().flatten() {
            if !bp.placed.is_empty() {
                continue;
            }
            // At the first stop every loaded module is new.
            let bound = if first {
                self.bind(bp, None)
            } else {
                modules.iter().fold(false, |acc, (base, image)| {
                    self.bind(bp, Some((*base, image.as_str()))) || acc
                })
            };
            if bound {
                self.out.event(
                    "breakpoint",
                    json!({"reason": "changed", "breakpoint": bp.to_json()}),
                );
            }
        }
        self.breakpoints = breakpoints;
    }

    fn add_symbol_folder(&mut self, folder: &str) {
        if !self
            .symbol_folders
            .iter()
            .any(|f| f.eq_ignore_ascii_case(folder))
        {
            self.symbol_folders.push(folder.to_string());
            self.update_symbol_path();
        }
    }

    fn update_symbol_path(&self) {
        let Some(engine) = &self.engine else { return };
        let mut parts = self.symbol_folders.clone();
        parts.extend(self.symbol_server.clone());
        let path = parts.join(";");
        log::debug!("debug host: symbol path {path}");
        engine.set_symbol_path(&path);
    }

    // --------------------------------------------------- stack, variables

    fn stack_trace(&mut self, request: &Request) -> Result<Value, String> {
        let engine = self.stopped()?;
        let thread = match request
            .i64_arg("threadId")
            .and_then(|t| u32::try_from(t).ok())
        {
            Some(t) => {
                engine.select_thread(t)?;
                t
            }
            None => engine.current_thread().unwrap_or(0),
        };
        let start = request.i64_arg("startFrame").unwrap_or(0).max(0) as usize;
        let levels = match request.i64_arg("levels").unwrap_or(0) {
            n if n > 0 => n as usize,
            _ => MAX_FRAMES,
        };
        let stack = engine.stack(MAX_FRAMES);
        let mut frames = Vec::new();
        let mut ids = Vec::new();
        for (i, frame) in stack.iter().enumerate().skip(start).take(levels) {
            // A caller's return address can be on the next line: look up
            // the call instruction instead.
            let lookup = if i == 0 {
                frame.instruction
            } else {
                frame.instruction.saturating_sub(1)
            };
            let module = engine.module_at(frame.instruction);
            // `module!symbol`; a bare module name means no symbol.
            let name = match engine.name_at(lookup) {
                Some((name, _)) if name.contains('!') => name,
                _ => match &module {
                    Some((image, base)) => {
                        format!("{image}+0x{:x}", frame.instruction - base)
                    }
                    None => format!("0x{:016x}", frame.instruction),
                },
            };
            ids.push((thread, frame.frame_number));
            let id = self.frames.len() + ids.len();
            let mut value = json!({
                "id": id,
                "name": name,
                "line": 0,
                "column": 0,
                "instructionPointerReference": format!("0x{:x}", frame.instruction),
            });
            if let Some((image, _)) = module {
                value["moduleId"] = json!(image);
            }
            match engine.line_at(lookup) {
                Some((file, line)) => {
                    let short = file.rsplit(['\\', '/']).next().unwrap_or(&file).to_string();
                    value["source"] = json!({"name": short, "path": file});
                    value["line"] = json!(line);
                    value["column"] = json!(1);
                }
                None => value["presentationHint"] = json!("subtle"),
            }
            frames.push(value);
        }
        let total = stack.len();
        self.frames.extend(ids);
        Ok(json!({"stackFrames": frames, "totalFrames": total}))
    }

    fn scopes(&mut self, request: &Request) -> Result<Value, String> {
        let engine = self.stopped()?;
        let id = request.i64_arg("frameId").unwrap_or(0);
        let &(thread, frame) = usize::try_from(id)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| self.frames.get(i))
            .ok_or_else(|| format!("unknown frame {id}"))?;
        engine.select_thread(thread)?;
        engine.select_frame(frame)?;
        let locals = engine.model()?.locals()?;
        self.var_refs.push(locals);
        Ok(json!({"scopes": [{
            "name": "Locals",
            "presentationHint": "locals",
            "variablesReference": self.var_refs.len(),
            "expensive": false,
        }]}))
    }

    /// The children of a variables reference, by pages (`start`, `count`,
    /// at most [`values::PAGE`]); `more` says whether others follow.
    fn variables(&mut self, request: &Request) -> Result<Value, String> {
        self.stopped()?.model()?;
        let id = request.i64_arg("variablesReference").unwrap_or(0);
        let (start, count) = values::page(&request.arguments);
        let node = usize::try_from(id)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| self.var_refs.get_mut(i))
            .ok_or_else(|| format!("unknown variables reference {id}"))?;
        let (children, more) = node.page(start, count);
        let model = self.stopped()?.model()?;
        let described: Vec<_> = children
            .into_iter()
            .map(|child| (child.name.clone(), child.describe(model)))
            .collect();
        let mut variables = Vec::with_capacity(described.len());
        for (name, described) in described {
            let reference = match described.expand {
                Some(node) => {
                    self.var_refs.push(node);
                    self.var_refs.len()
                }
                None => 0,
            };
            variables.push(json!({
                "name": name,
                "value": described.value,
                "type": described.type_name,
                "variablesReference": reference,
            }));
        }
        Ok(json!({ "variables": variables, "more": more }))
    }
}

fn capabilities() -> Value {
    json!({
        "supportsConfigurationDoneRequest": true,
        "supportsTerminateRequest": true,
        "supportTerminateDebuggee": true,
        "supportsSteppingGranularity": false,
        "supportsEvaluateForHovers": false,
        "supportsSetVariable": false,
        "exceptionBreakpointFilters": [],
    })
}

/// `%LOCALAPPDATA%\Fennec\debug\symbols`.
fn default_symbol_cache() -> Option<String> {
    let base = std::env::var("LOCALAPPDATA").ok()?;
    Some(format!(r"{base}\Fennec\debug\symbols"))
}

/// The code of `line` of `file` in the module named `module`, or of the
/// next line that has some (at most [`NEXT_CODE_LINES`] further): offset,
/// the PDB's file name and the line bound.
fn line_with_code(
    engine: &Engine,
    module: &str,
    file: &str,
    line: u32,
) -> Option<(u64, String, u32)> {
    (line..=line + NEXT_CODE_LINES).find_map(|candidate| {
        let offset = engine.source_offset(module, file, candidate)?;
        let (pdb_file, bound) = engine.line_at(offset)?;
        (bound >= line).then_some((offset, pdb_file, bound))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn prefers_the_debugging_tools_over_system32() {
        let kits = PathBuf::from(r"C:\Kits\dbgeng.dll");
        let system = PathBuf::from(r"C:\Windows\System32\dbgeng.dll");
        let candidates = [kits.clone(), system.clone()];
        assert_eq!(pick_dbgeng(&candidates, |_| true), Some(kits));
        assert_eq!(
            pick_dbgeng(&candidates, |p| p.starts_with(r"C:\Windows")),
            Some(system)
        );
        assert_eq!(pick_dbgeng(&candidates, |_| false), None);
    }

    #[test]
    fn system32_is_always_a_candidate() {
        let candidates = dbgeng_candidates();
        assert!(candidates.last().is_some_and(
            |p| p.ends_with(r"System32\dbgeng.dll") || p.ends_with(r"system32\dbgeng.dll")
        ));
    }
}

//! DbgEng behind a small safe surface. Every call is made on the thread that
//! created the client (DbgEng clients are bound to it), except
//! [`Interrupter::interrupt`], which DbgEng allows from any thread.

use super::model::Model;
use super::natvis;
use crate::dap::Out;
use crate::exceptions::{self, BreakCause, Call, Target};
use serde_json::json;
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HMODULE, S_FALSE};
use windows::Win32::System::Diagnostics::Debug::Extensions::*;
use windows::Win32::System::Diagnostics::Debug::{
    EXCEPTION_RECORD64, SYMOPT_AUTO_PUBLICS, SYMOPT_CASE_INSENSITIVE, SYMOPT_DEFERRED_LOADS,
    SYMOPT_FAIL_CRITICAL_ERRORS, SYMOPT_LOAD_LINES, SYMOPT_NO_PROMPTS, SYMOPT_OMAP_FIND_NEAREST,
    SYMOPT_UNDNAME,
};
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::DEBUG_ONLY_THIS_PROCESS;
use windows::core::{GUID, HRESULT, Interface, PCWSTR, Ref, implement, s, w};

/// How far back to look for the assertion's call of a debug break, in bytes:
/// it was under 256 for all those of UE 5.7's Core and RenderCore and of a
/// large project's DebugGame module.
const ASSERT_CODE_LEN: u64 = 512;

/// What `WaitForEvent` returns for an exit interrupt (winerror.h).
const E_PENDING: HRESULT = HRESULT(0x8000_000A_u32 as i32);
/// More than the code of `DbgUiRemoteBreakin`, in bytes.
const REMOTE_BREAKIN_LEN: u64 = 0x100;

/// Address of `ntdll!DbgUiRemoteBreakin`.
fn remote_breakin() -> Option<u64> {
    let ntdll = unsafe { GetModuleHandleW(w!("ntdll.dll")) }.ok()?;
    let function = unsafe { GetProcAddress(ntdll, s!("DbgUiRemoteBreakin")) }?;
    Some(function as usize as u64)
}

/// `dbgeng.dll` to load: the Debugging Tools of the Windows SDK when they
/// are installed (a newer engine), else the one of Windows.
pub fn dbgeng_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(root) = std::env::var_os(var) {
            candidates.push(
                PathBuf::from(root)
                    .join(r"Windows Kits\10\Debuggers\x64")
                    .join("dbgeng.dll"),
            );
        }
    }
    candidates.push(system_dir().join("dbgeng.dll"));
    candidates
}

/// The first candidate that exists.
pub fn pick_dbgeng(candidates: &[PathBuf], exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    candidates.iter().find(|p| exists(p)).cloned()
}

fn system_dir() -> PathBuf {
    let mut buf = [0u16; 260];
    let len = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if len > 0 && len < buf.len() {
        PathBuf::from(String::from_utf16_lossy(&buf[..len]))
    } else {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        PathBuf::from(root).join("System32")
    }
}

/// `s` as a NUL-terminated UTF-16 string.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Reads a string DbgEng writes into a caller's buffer, growing the buffer
/// when DbgEng says it was too small.
fn read_wide(
    mut call: impl FnMut(&mut [u16], &mut u32) -> windows::core::Result<()>,
) -> Option<String> {
    let mut buf = vec![0u16; 512];
    for _ in 0..2 {
        let mut size = 0u32;
        call(&mut buf, &mut size).ok()?;
        let size = size as usize;
        if size > buf.len() {
            buf = vec![0u16; size];
            continue;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        return Some(String::from_utf16_lossy(&buf[..end]));
    }
    None
}

/// What the event callbacks saw since the engine thread last looked.
#[derive(Debug, Default)]
pub struct EventLog {
    /// Break on each module load (set while some breakpoint is not bound).
    pub break_on_load: bool,
    /// Engine ids of the breakpoints hit.
    pub breakpoints: Vec<u32>,
    pub exception: Option<ExceptionEvent>,
    /// Modules loaded: base and image path.
    pub modules: Vec<(u64, String)>,
    pub exit_code: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExceptionEvent {
    pub code: u32,
    pub first_chance: bool,
    pub address: u64,
}

/// `DEBUG_STATUS_*` returned by a callback. Any success code is accepted by
/// DbgEng as the callback's choice; `windows` turns an `Err` into its code.
fn status(code: u32) -> windows::core::Result<()> {
    if code == DEBUG_STATUS_NO_CHANGE {
        Ok(())
    } else {
        Err(windows::core::Error::from_hresult(HRESULT(code as i32)))
    }
}

fn pcwstr_to_string(p: &PCWSTR) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { p.to_string() }.unwrap_or_default()
    }
}

#[implement(IDebugEventCallbacksWide)]
struct Events {
    log: Arc<Mutex<EventLog>>,
}

impl Events {
    fn log(&self) -> std::sync::MutexGuard<'_, EventLog> {
        self.log.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl IDebugEventCallbacksWide_Impl for Events_Impl {
    fn GetInterestMask(&self) -> windows::core::Result<u32> {
        Ok(DEBUG_EVENT_BREAKPOINT
            | DEBUG_EVENT_EXCEPTION
            | DEBUG_EVENT_CREATE_PROCESS
            | DEBUG_EVENT_LOAD_MODULE
            | DEBUG_EVENT_EXIT_PROCESS)
    }

    fn Breakpoint(&self, bp: Ref<'_, IDebugBreakpoint2>) -> windows::core::Result<()> {
        if let Ok(bp) = bp.ok()
            && let Ok(id) = unsafe { bp.GetId() }
        {
            self.log().breakpoints.push(id);
        }
        status(DEBUG_STATUS_BREAK)
    }

    fn Exception(
        &self,
        exception: *const EXCEPTION_RECORD64,
        firstchance: u32,
    ) -> windows::core::Result<()> {
        let Some(record) = (unsafe { exception.as_ref() }) else {
            return status(DEBUG_STATUS_NO_CHANGE);
        };
        let event = ExceptionEvent {
            code: record.ExceptionCode.0 as u32,
            first_chance: firstchance != 0,
            address: record.ExceptionAddress,
        };
        if exceptions::is_breakpoint(event.code) || !event.first_chance {
            self.log().exception = Some(event);
            status(DEBUG_STATUS_BREAK)
        } else {
            // First chance: the program's own handlers get it.
            status(DEBUG_STATUS_GO_NOT_HANDLED)
        }
    }

    fn CreateThread(&self, _: u64, _: u64, _: u64) -> windows::core::Result<()> {
        status(DEBUG_STATUS_NO_CHANGE)
    }

    fn ExitThread(&self, _: u32) -> windows::core::Result<()> {
        status(DEBUG_STATUS_NO_CHANGE)
    }

    #[allow(clippy::too_many_arguments)]
    fn CreateProcessA(
        &self,
        _: u64,
        _: u64,
        baseoffset: u64,
        _: u32,
        _: &PCWSTR,
        imagename: &PCWSTR,
        _: u32,
        _: u32,
        _: u64,
        _: u64,
        _: u64,
    ) -> windows::core::Result<()> {
        self.log()
            .modules
            .push((baseoffset, pcwstr_to_string(imagename)));
        status(DEBUG_STATUS_NO_CHANGE)
    }

    fn ExitProcess(&self, exitcode: u32) -> windows::core::Result<()> {
        self.log().exit_code = Some(exitcode);
        status(DEBUG_STATUS_BREAK)
    }

    fn LoadModule(
        &self,
        _: u64,
        baseoffset: u64,
        _: u32,
        _: &PCWSTR,
        imagename: &PCWSTR,
        _: u32,
        _: u32,
    ) -> windows::core::Result<()> {
        let mut log = self.log();
        log.modules.push((baseoffset, pcwstr_to_string(imagename)));
        status(if log.break_on_load {
            DEBUG_STATUS_BREAK
        } else {
            DEBUG_STATUS_NO_CHANGE
        })
    }

    fn UnloadModule(&self, _: &PCWSTR, _: u64) -> windows::core::Result<()> {
        status(DEBUG_STATUS_NO_CHANGE)
    }

    fn SystemError(&self, _: u32, _: u32) -> windows::core::Result<()> {
        status(DEBUG_STATUS_NO_CHANGE)
    }

    fn SessionStatus(&self, _: u32) -> windows::core::Result<()> {
        Ok(())
    }

    fn ChangeDebuggeeState(&self, _: u32, _: u64) -> windows::core::Result<()> {
        Ok(())
    }

    fn ChangeEngineState(&self, _: u32, _: u64) -> windows::core::Result<()> {
        Ok(())
    }

    fn ChangeSymbolState(&self, _: u32, _: u64) -> windows::core::Result<()> {
        Ok(())
    }
}

/// The debuggee's `OutputDebugString` becomes `output` events; the engine's
/// own messages go to the log.
#[implement(IDebugOutputCallbacksWide)]
struct Output {
    out: Arc<Out>,
    capture: Arc<Mutex<Option<String>>>,
}

impl IDebugOutputCallbacksWide_Impl for Output_Impl {
    fn Output(&self, mask: u32, text: &PCWSTR) -> windows::core::Result<()> {
        let text = pcwstr_to_string(text);
        if mask & DEBUG_OUTPUT_DEBUGGEE == 0
            && let Some(buf) = self
                .capture
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .as_mut()
        {
            buf.push_str(&text);
            return Ok(());
        }
        if mask & DEBUG_OUTPUT_DEBUGGEE != 0 {
            self.out
                .event("output", json!({"category": "stdout", "output": text}));
        } else if mask & (DEBUG_OUTPUT_ERROR | DEBUG_OUTPUT_WARNING) != 0 {
            log::debug!("dbgeng: {}", text.trim_end());
        } else {
            log::trace!("dbgeng: {}", text.trim_end());
        }
        Ok(())
    }
}

/// Breaks a running `WaitForEvent` from another thread.
#[derive(Clone)]
pub struct Interrupter(IDebugControl4);

// SAFETY: DbgEng documents `SetInterrupt` as callable from any thread; it is
// the only method this type exposes.
unsafe impl Send for Interrupter {}
unsafe impl Sync for Interrupter {}

impl Interrupter {
    /// `active`: stop the target (a break-in); otherwise only make
    /// `WaitForEvent` return, the target still running.
    pub fn interrupt(&self, active: bool) {
        let flags = if active {
            DEBUG_INTERRUPT_ACTIVE
        } else {
            DEBUG_INTERRUPT_EXIT
        };
        if let Err(e) = unsafe { self.0.SetInterrupt(flags) } {
            log::debug!("debug host: SetInterrupt: {e}");
        }
    }
}

/// What `WaitForEvent` ended with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// The target stopped (an event, a step, a break-in).
    Break,
    /// It still runs (timeout or exit interrupt).
    Running,
    /// No more process.
    Gone,
}

/// One frame of a stack.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub instruction: u64,
    pub frame_number: u32,
}

/// A source location bound by a breakpoint.
#[derive(Debug, Clone)]
pub struct SourceEntry {
    pub module: u64,
    pub offset: u64,
}

pub struct Engine {
    /// The data model, for the locals (natvis); `None` if this DbgEng has
    /// none. First: released before the client.
    model: Option<Model>,
    client: IDebugClient5,
    control: IDebugControl4,
    symbols: IDebugSymbols3,
    data: IDebugDataSpaces,
    registers: IDebugRegisters,
    system: IDebugSystemObjects4,
    _events: IDebugEventCallbacksWide,
    _output: IDebugOutputCallbacksWide,
    capture: Arc<Mutex<Option<String>>>,
    pub log: Arc<Mutex<EventLog>>,
    _module: HMODULE,
}

type DebugCreateFn = unsafe extern "system" fn(*const GUID, *mut *mut c_void) -> HRESULT;

impl Engine {
    /// Loads `dbgeng.dll` by full path and sets the engine up.
    pub fn load(out: Arc<Out>) -> Result<Engine, String> {
        let dll = pick_dbgeng(&dbgeng_candidates(), Path::is_file)
            .ok_or("dbgeng.dll was not found (Windows Kits or System32)")?;
        log::info!("debug host: loading {}", dll.display());
        let path = wide(&dll.to_string_lossy());
        // Altered search path: its dbghelp.dll is the one next to it.
        let module =
            unsafe { LoadLibraryExW(PCWSTR(path.as_ptr()), None, LOAD_WITH_ALTERED_SEARCH_PATH) }
                .map_err(|e| format!("cannot load {}: {e}", dll.display()))?;
        let create = unsafe { GetProcAddress(module, s!("DebugCreate")) }
            .ok_or_else(|| format!("{} has no DebugCreate", dll.display()))?;
        // SAFETY: DebugCreate has this signature (dbgeng.h).
        let create = unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, DebugCreateFn>(create)
        };
        let mut raw = std::ptr::null_mut();
        unsafe { create(&IDebugClient5::IID, &mut raw) }
            .ok()
            .map_err(|e| format!("DebugCreate: {e}"))?;
        // SAFETY: DebugCreate succeeded and gave an owned IDebugClient5.
        let client = unsafe { IDebugClient5::from_raw(raw) };
        let err = |what: &str, e: windows::core::Error| format!("{what}: {e}");
        let control: IDebugControl4 = client.cast().map_err(|e| err("IDebugControl4", e))?;
        let symbols: IDebugSymbols3 = client.cast().map_err(|e| err("IDebugSymbols3", e))?;
        let data: IDebugDataSpaces = client.cast().map_err(|e| err("IDebugDataSpaces", e))?;
        let registers: IDebugRegisters = client.cast().map_err(|e| err("IDebugRegisters", e))?;
        let system: IDebugSystemObjects4 =
            client.cast().map_err(|e| err("IDebugSystemObjects4", e))?;
        let log = Arc::new(Mutex::new(EventLog::default()));
        let events: IDebugEventCallbacksWide = Events { log: log.clone() }.into();
        let capture = Arc::new(Mutex::new(None));
        let output: IDebugOutputCallbacksWide = Output {
            out,
            capture: capture.clone(),
        }
        .into();
        unsafe {
            client
                .SetEventCallbacksWide(&events)
                .map_err(|e| err("SetEventCallbacks", e))?;
            client
                .SetOutputCallbacksWide(&output)
                .map_err(|e| err("SetOutputCallbacks", e))?;
            client
                .SetOutputMask(
                    DEBUG_OUTPUT_NORMAL
                        | DEBUG_OUTPUT_ERROR
                        | DEBUG_OUTPUT_WARNING
                        | DEBUG_OUTPUT_DEBUGGEE,
                )
                .map_err(|e| err("SetOutputMask", e))?;
            symbols
                .SetSymbolOptions(
                    SYMOPT_DEFERRED_LOADS
                        | SYMOPT_LOAD_LINES
                        | SYMOPT_UNDNAME
                        | SYMOPT_CASE_INSENSITIVE
                        | SYMOPT_FAIL_CRITICAL_ERRORS
                        | SYMOPT_NO_PROMPTS
                        | SYMOPT_OMAP_FIND_NEAREST
                        | SYMOPT_AUTO_PUBLICS,
                )
                .map_err(|e| err("SetSymbolOptions", e))?;
            // Steps go by source line.
            control
                .SetCodeLevel(DEBUG_LEVEL_SOURCE)
                .map_err(|e| err("SetCodeLevel", e))?;
            // Stop once the process exists, so breakpoints can be set.
            control
                .AddEngineOptions(DEBUG_ENGOPT_INITIAL_BREAK)
                .map_err(|e| err("AddEngineOptions", e))?;
            control.SetRadix(10).map_err(|e| err("SetRadix", e))?;
        }
        let model = Model::new(&client)
            .inspect_err(|e| log::warn!("debug host: {e}"))
            .ok();
        let engine = Engine {
            model,
            client,
            control,
            symbols,
            data,
            registers,
            system,
            _events: events,
            _output: output,
            capture,
            log,
            _module: module,
        };
        engine.second_chance_only().map_err(|e| err("filters", e))?;
        Ok(engine)
    }

    /// Exceptions stop at their second chance only (the program's handlers
    /// see them first), breakpoints and steps aside.
    fn second_chance_only(&self) -> windows::core::Result<()> {
        let (mut events, mut specific, mut arbitrary) = (0, 0, 0);
        unsafe {
            self.control
                .GetNumberEventFilters(&mut events, &mut specific, &mut arbitrary)?
        };
        let count = specific + arbitrary;
        if count == 0 {
            return Ok(());
        }
        let mut params = vec![DEBUG_EXCEPTION_FILTER_PARAMETERS::default(); count as usize];
        unsafe {
            self.control
                .GetExceptionFilterParameters(count, None, events, params.as_mut_ptr())?
        };
        for p in &mut params {
            if !exceptions::keeps_engine_filter(p.ExceptionCode) {
                p.ExecutionOption = DEBUG_FILTER_SECOND_CHANCE_BREAK;
                p.ContinueOption = DEBUG_FILTER_GO_NOT_HANDLED;
            }
        }
        unsafe { self.control.SetExceptionFilterParameters(&params) }
    }

    /// Runs a debugger command and returns what it printed.
    pub fn execute(&self, command: &str) -> String {
        *self.capture.lock().unwrap_or_else(|p| p.into_inner()) = Some(String::new());
        let wide_command = wide(command);
        let result = unsafe {
            self.control.ExecuteWide(
                DEBUG_OUTCTL_THIS_CLIENT,
                PCWSTR(wide_command.as_ptr()),
                DEBUG_EXECUTE_NOT_LOGGED | DEBUG_EXECUTE_NO_REPEAT,
            )
        };
        let text = self
            .capture
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
            .unwrap_or_default();
        if let Err(e) = result {
            log::debug!("debug host: {command}: {e}");
        }
        text
    }

    pub fn interrupter(&self) -> Interrupter {
        Interrupter(self.control.clone())
    }

    pub fn log(&self) -> std::sync::MutexGuard<'_, EventLog> {
        self.log.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn set_symbol_path(&self, path: &str) {
        let path = wide(path);
        if let Err(e) = unsafe { self.symbols.SetSymbolPathWide(PCWSTR(path.as_ptr())) } {
            log::warn!("debug host: symbol path: {e}");
        }
    }

    /// Starts `command_line` under the debugger, with the host's
    /// environment. Only this process is debugged (not the processes it
    /// starts); it stays in the host's job.
    pub fn create_process(&self, command_line: &str, cwd: Option<&str>) -> Result<(), String> {
        let options = DEBUG_CREATE_PROCESS_OPTIONS {
            CreateFlags: DEBUG_ONLY_THIS_PROCESS.0,
            EngCreateFlags: DEBUG_ECREATE_PROCESS_DEFAULT,
            VerifierFlags: 0,
            Reserved: 0,
        };
        let command = wide(command_line);
        let cwd = cwd.map(wide);
        unsafe {
            self.client.CreateProcess2Wide(
                0,
                PCWSTR(command.as_ptr()),
                (&options as *const DEBUG_CREATE_PROCESS_OPTIONS).cast(),
                std::mem::size_of::<DEBUG_CREATE_PROCESS_OPTIONS>() as u32,
                cwd.as_ref().map_or(PCWSTR::null(), |c| PCWSTR(c.as_ptr())),
                PCWSTR::null(),
            )
        }
        .map_err(|e| format!("cannot start {command_line}: {}", e.message()))
    }

    /// The error carries the HRESULT (`0x80070005`): its text is in the
    /// language of Windows, so Fennec reads the code
    /// (`crate::attach::AttachError`).
    pub fn attach(&self, pid: u32) -> Result<(), String> {
        unsafe { self.client.AttachProcess(0, pid, DEBUG_ATTACH_DEFAULT) }.map_err(|e| {
            format!(
                "cannot attach to process {pid}: {} ({:#010x})",
                e.message().trim(),
                e.code().0 as u32
            )
        })
    }

    /// Ending or killing the host detaches from the current process
    /// instead of killing it (`DebugSetProcessKillOnExit(FALSE)`).
    pub fn detach_on_exit(&self) -> Result<(), String> {
        unsafe { self.client.AddProcessOptions(DEBUG_PROCESS_DETACH_ON_EXIT) }
            .map_err(|e| format!("detach on exit: {e}"))
    }

    /// Waits up to `timeout_ms` for the target to stop.
    pub fn wait(&self, timeout_ms: u32) -> Wait {
        // Not the wrapper of `windows`, which hides `S_FALSE` (time out).
        // SAFETY: a call of the interface's own method on a live interface.
        let result = unsafe {
            (Interface::vtable(&self.control).WaitForEvent)(
                Interface::as_raw(&self.control),
                DEBUG_WAIT_DEFAULT,
                timeout_ms,
            )
        };
        // The execution status is wrong after a time out: it reads
        // `DEBUG_STATUS_BREAK`, with the target running or not created yet.
        // `E_PENDING`: an exit interrupt, no stop either.
        if result == S_FALSE || result == E_PENDING {
            return Wait::Running;
        }
        // A pending interrupt would make DbgEng give up loading symbols.
        let _ = unsafe { self.control.GetInterrupt() };
        if let Err(e) = result.ok() {
            log::trace!("debug host: WaitForEvent: {e}");
        }
        match unsafe { self.control.GetExecutionStatus() } {
            Ok(DEBUG_STATUS_BREAK) => Wait::Break,
            Ok(DEBUG_STATUS_NO_DEBUGGEE) | Err(_) => Wait::Gone,
            Ok(_) => Wait::Running,
        }
    }

    pub fn go(&self) -> Result<(), String> {
        self.set_status(DEBUG_STATUS_GO)
    }

    pub fn step_over(&self) -> Result<(), String> {
        self.set_status(DEBUG_STATUS_STEP_OVER)
    }

    pub fn step_into(&self) -> Result<(), String> {
        self.set_status(DEBUG_STATUS_STEP_INTO)
    }

    /// Runs until the current function returns (`gu`).
    pub fn step_out(&self) -> Result<(), String> {
        let command = wide("gu");
        unsafe {
            self.control.ExecuteWide(
                DEBUG_OUTCTL_IGNORE,
                PCWSTR(command.as_ptr()),
                DEBUG_EXECUTE_NOT_LOGGED | DEBUG_EXECUTE_NO_REPEAT,
            )
        }
        .map_err(|e| format!("step out: {e}"))
    }

    fn set_status(&self, status: u32) -> Result<(), String> {
        unsafe { self.control.SetExecutionStatus(status) }.map_err(|e| e.message())
    }

    /// Stops the running target; the next [`Engine::wait`] sees it. A step
    /// under way is dropped.
    pub fn break_in(&self) {
        // After a wait that timed out, DbgEng takes the target for stopped
        // and ignores `SetInterrupt` until the status is put right.
        if let Err(e) = self.go() {
            log::debug!("debug host: break in: {e}");
        }
        self.interrupter().interrupt(true);
    }

    /// The current thread is one made by a break-in (`DbgUiRemoteBreakin`).
    /// Told by address: the symbols of `ntdll` may be missing at that time.
    /// Windows maps `ntdll` at one address in every process.
    pub fn on_breakin_thread(&self) -> bool {
        let Some(start) = remote_breakin() else {
            return false;
        };
        let code = start..start + REMOTE_BREAKIN_LEN;
        self.stack(6).iter().any(|f| code.contains(&f.instruction))
    }

    pub fn terminate(&self) {
        unsafe {
            if let Err(e) = self.client.TerminateProcesses() {
                log::debug!("debug host: TerminateProcesses: {e}");
            }
            let _ = self.client.EndSession(DEBUG_END_ACTIVE_TERMINATE);
        }
    }

    pub fn detach(&self) {
        unsafe {
            if let Err(e) = self.client.DetachProcesses() {
                log::debug!("debug host: DetachProcesses: {e}");
            }
            let _ = self.client.EndSession(DEBUG_END_ACTIVE_DETACH);
        }
    }

    /// Ends the session of a process that is gone.
    pub fn end(&self) {
        let _ = unsafe { self.client.EndSession(DEBUG_END_PASSIVE) };
    }

    // ------------------------------------------------------------- threads

    /// Engine id and system id of each thread.
    pub fn threads(&self) -> Vec<(u32, u32)> {
        let Ok(count) = (unsafe { self.system.GetNumberThreads() }) else {
            return Vec::new();
        };
        let mut ids = vec![0u32; count as usize];
        let mut sys = vec![0u32; count as usize];
        if count == 0
            || unsafe {
                self.system.GetThreadIdsByIndex(
                    0,
                    count,
                    Some(ids.as_mut_ptr()),
                    Some(sys.as_mut_ptr()),
                )
            }
            .is_err()
        {
            return Vec::new();
        }
        ids.into_iter().zip(sys).collect()
    }

    pub fn current_thread(&self) -> Option<u32> {
        unsafe { self.system.GetCurrentThreadSystemId() }.ok()
    }

    pub fn select_thread(&self, system_id: u32) -> Result<(), String> {
        unsafe {
            let id = self
                .system
                .GetThreadIdBySystemId(system_id)
                .map_err(|_| format!("no thread {system_id}"))?;
            self.system
                .SetCurrentThreadId(id)
                .map_err(|e| format!("thread {system_id}: {e}"))
        }
    }

    pub fn process_id(&self) -> Option<u32> {
        unsafe { self.system.GetCurrentProcessSystemId() }.ok()
    }

    // --------------------------------------------------------------- stack

    pub fn stack(&self, max: usize) -> Vec<Frame> {
        let mut frames = vec![DEBUG_STACK_FRAME::default(); max];
        let mut filled = 0u32;
        if unsafe {
            self.control
                .GetStackTrace(0, 0, 0, &mut frames, Some(&mut filled))
        }
        .is_err()
        {
            return Vec::new();
        }
        frames.truncate(filled as usize);
        frames
            .into_iter()
            .map(|f| Frame {
                instruction: f.InstructionOffset,
                frame_number: f.FrameNumber,
            })
            .collect()
    }

    /// `module!function` at `offset`, and the displacement.
    pub fn name_at(&self, offset: u64) -> Option<(String, u64)> {
        let mut displacement = 0u64;
        let name = read_wide(|buf, size| unsafe {
            self.symbols
                .GetNameByOffsetWide(offset, Some(buf), Some(size), Some(&mut displacement))
        })?;
        Some((name, displacement))
    }

    /// Reads the debuggee's memory; fewer bytes than asked at the edge of
    /// what is mapped, none if `offset` is not.
    fn read(&self, offset: u64, len: usize) -> Vec<u8> {
        let mut buf = vec![0u8; len];
        let mut read = 0u32;
        let result = unsafe {
            self.data
                .ReadVirtual(offset, buf.as_mut_ptr().cast(), len as u32, Some(&mut read))
        };
        buf.truncate(if result.is_ok() { read as usize } else { 0 });
        buf
    }

    /// The return address of the last call the current thread's top function
    /// (stopped at `instruction`) made: still just under the top of the
    /// stack. `None` if it made none.
    pub fn last_return(&self, instruction: u64) -> Option<u64> {
        let top = unsafe { self.registers.GetStackOffset() }.ok()?;
        let bytes = self.read(top.checked_sub(8)?, 8);
        let address = u64::from_le_bytes(bytes.try_into().ok()?);
        // Left there by another function otherwise.
        let (called_in, _) = self.name_at(address)?;
        (called_in == self.name_at(instruction)?.0).then_some(address)
    }

    /// Why a function breaks after a call that returned to `address`: this
    /// call, or the nearest one before it in the function that says so.
    ///
    /// An older call to an ensure's function counts only if it belongs to
    /// the same statement: its arguments alone were destroyed since, on the
    /// same source line. Otherwise that ensure may well have passed, and
    /// the break be another one, which must stop.
    ///
    /// The bytes before the break itself are no proof: an optimized build
    /// makes the assertions of a function share one `int3`.
    pub fn break_cause(&self, address: u64) -> Option<BreakCause> {
        let (_, displacement) = self.name_at(address)?;
        let (_, module) = self.module_at(address)?;
        let len = displacement.min(ASSERT_CODE_LEN);
        let code = self.read(address - len, len as usize);
        if code.len() as u64 != len {
            return None;
        }
        // The call and the import table are in the module of the break:
        // bytes that only look like a call must not load other symbols.
        let in_module = |at: u64| self.module_at(at).is_some_and(|(_, base)| base == module);
        let callee = |call: &Call| {
            let target = match call.target {
                Target::Direct(target) => in_module(target).then_some(target)?,
                Target::Indirect(slot) => {
                    let slot = in_module(slot).then(|| self.read(slot, 8))?;
                    u64::from_le_bytes(slot.try_into().ok()?)
                }
            };
            self.name_at(target)
                .and_then(|(name, displacement)| (displacement == 0).then_some(name))
        };
        let mut last_call_seen = false;
        let mut only_destructions = true;
        for call in exceptions::calls_before(&code, address) {
            let Some(name) = callee(&call) else {
                continue;
            };
            let is_last = call.returns_to == address;
            last_call_seen |= is_last;
            match exceptions::break_cause(&name) {
                Some(BreakCause::Ensure) => {
                    let same_statement = is_last
                        || (last_call_seen
                            && only_destructions
                            && self
                                .line_at(call.at)
                                .is_some_and(|line| self.line_at(address - 1) == Some(line)));
                    return same_statement.then_some(BreakCause::Ensure);
                }
                Some(cause) => return Some(cause),
                None => only_destructions &= exceptions::destroys_arguments(&name),
            }
        }
        None
    }

    /// Source file and line of `offset`.
    pub fn line_at(&self, offset: u64) -> Option<(String, u32)> {
        let mut line = 0u32;
        let file = read_wide(|buf, size| unsafe {
            self.symbols
                .GetLineByOffsetWide(offset, Some(&mut line), Some(buf), Some(size), None)
        })?;
        Some((file, line))
    }

    /// Image file name of the module holding `offset`, and its base.
    pub fn module_at(&self, offset: u64) -> Option<(String, u64)> {
        let mut base = 0u64;
        unsafe {
            self.symbols
                .GetModuleByOffset(offset, 0, None, Some(&mut base))
                .ok()?
        };
        let image = read_wide(|buf, size| unsafe {
            self.symbols.GetModuleNameStringWide(
                DEBUG_MODNAME_IMAGE,
                DEBUG_ANY_ID,
                base,
                Some(buf),
                Some(size),
            )
        })?;
        let name = image
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&image)
            .to_string();
        Some((name, base))
    }

    // --------------------------------------------------------- breakpoints

    /// The loaded modules: base and image path.
    pub fn modules(&self) -> Vec<(u64, String)> {
        let (mut loaded, mut unloaded) = (0u32, 0u32);
        if unsafe { self.symbols.GetNumberModules(&mut loaded, &mut unloaded) }.is_err() {
            return Vec::new();
        }
        (0..loaded)
            .filter_map(|i| {
                let base = unsafe { self.symbols.GetModuleByIndex(i) }.ok()?;
                let image = read_wide(|buf, size| unsafe {
                    self.symbols.GetModuleNameStringWide(
                        DEBUG_MODNAME_IMAGE,
                        DEBUG_ANY_ID,
                        base,
                        Some(buf),
                        Some(size),
                    )
                })?;
                Some((base, image))
            })
            .collect()
    }

    /// DbgEng's name of the module at `base` (`UnrealEditor_Game`), for
    /// `module!symbol` expressions.
    pub fn module_name(&self, base: u64) -> Option<String> {
        read_wide(|buf, size| unsafe {
            self.symbols.GetModuleNameStringWide(
                DEBUG_MODNAME_MODULE,
                DEBUG_ANY_ID,
                base,
                Some(buf),
                Some(size),
            )
        })
    }

    /// Code for exactly `line` of `file` in the module named `module`, by
    /// the source line expression `` `module!file:line` ``: only that
    /// module's line table is read.
    pub fn source_offset(&self, module: &str, file: &str, line: u32) -> Option<u64> {
        let expression = wide(&format!("`{module}!{file}:{line}`"));
        let mut value = DEBUG_VALUE::default();
        unsafe {
            self.control
                .EvaluateWide(
                    PCWSTR(expression.as_ptr()),
                    DEBUG_VALUE_INT64,
                    &mut value,
                    None,
                )
                .ok()?;
            Some(value.Anonymous.Anonymous.I64)
        }
    }

    /// Code for `line` of `file` (or the next line that has code) in the
    /// loaded modules. Reads the line tables of every module: with many
    /// modules, prefer [`Engine::source_offset`] on the right ones.
    pub fn source_entries(&self, file: &str, line: u32) -> Vec<SourceEntry> {
        let file = wide(file);
        let mut entries = vec![DEBUG_SYMBOL_SOURCE_ENTRY::default(); 64];
        let mut available = 0u32;
        let found = unsafe {
            self.symbols.GetSourceEntriesByLineWide(
                line,
                PCWSTR(file.as_ptr()),
                DEBUG_GSEL_ALLOW_HIGHER | DEBUG_GSEL_NEAREST_ONLY,
                Some(&mut entries),
                Some(&mut available),
            )
        };
        if found.is_err() {
            return Vec::new();
        }
        entries.truncate((available as usize).min(64));
        entries
            .into_iter()
            .map(|e| SourceEntry {
                module: e.ModuleBase,
                offset: e.Offset,
            })
            .collect()
    }

    /// A code breakpoint at `offset`; its engine id.
    pub fn add_breakpoint(&self, offset: u64) -> Result<u32, String> {
        unsafe {
            let bp = ManuallyDrop::new(
                self.control
                    .AddBreakpoint2(DEBUG_BREAKPOINT_CODE, DEBUG_ANY_ID)
                    .map_err(|e| e.message())?,
            );
            let set = bp
                .SetOffset(offset)
                .and_then(|()| bp.AddFlags(DEBUG_BREAKPOINT_ENABLED))
                .and_then(|()| bp.GetId());
            match set {
                Ok(id) => Ok(id),
                Err(e) => {
                    let _ = self.control.RemoveBreakpoint2(&*bp);
                    Err(e.message())
                }
            }
        }
    }

    pub fn remove_breakpoint(&self, id: u32) {
        unsafe {
            if let Ok(bp) = self.control.GetBreakpointById2(id) {
                // Frees it: DbgEng does not count the references of its
                // breakpoints, and a `Release` after this crashes the host.
                let bp = ManuallyDrop::new(bp);
                let _ = self.control.RemoveBreakpoint2(&*bp);
            }
        }
    }

    // ----------------------------------------------------------- variables

    /// Makes `frame` of the current thread the scope of evaluations.
    pub fn select_frame(&self, frame: u32) -> Result<(), String> {
        unsafe { self.symbols.SetScopeFrameByIndex(frame) }
            .map_err(|e| format!("frame {frame}: {}", e.message()))
    }

    pub fn model(&self) -> Result<&Model, String> {
        self.model
            .as_ref()
            .ok_or_else(|| "this dbgeng.dll has no data model: locals cannot be read".into())
    }

    /// Loads the visualizers of a `.natvis` file; what DbgEng said if it
    /// failed. The engine's `Unreal.natvis` is loaded as DbgEng can read it
    /// ([`natvis`]), or as it is if that fails: `Some` says why.
    pub fn load_natvis(&self, path: &str) -> Result<Option<String>, String> {
        if natvis::is_unreal(Path::new(path)) {
            let adapted = natvis::write_adapted(Path::new(path)).and_then(|copy| {
                let loaded = self.nvload(&copy.to_string_lossy());
                let _ = std::fs::remove_file(&copy);
                loaded
            });
            match adapted {
                Ok(()) => return Ok(None),
                Err(why) => return self.nvload(path).map(|()| Some(why)),
            }
        }
        self.nvload(path).map(|()| None)
    }

    fn nvload(&self, path: &str) -> Result<(), String> {
        let said = self.execute(&format!(".nvload {path}"));
        log::info!("debug host: .nvload {path}: {}", said.trim());
        if said.to_ascii_lowercase().contains("successfully") {
            Ok(())
        } else {
            Err(said.trim().to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DbgEng's state belongs to the process (the host has one engine): with
    /// two at once, a wait may never end. Each test holds this lock.
    static ONE_ENGINE: Mutex<()> = Mutex::new(());

    /// Waits too short for the process to be created meanwhile, as when its
    /// creation is slow.
    #[test]
    fn a_wait_that_ends_before_the_process_exists_is_not_a_stop() {
        let _one = ONE_ENGINE.lock().unwrap_or_else(|p| p.into_inner());
        let engine = Engine::load(Arc::new(Out::new(Box::new(std::io::sink())))).unwrap();
        let cmd = std::env::var("ComSpec").unwrap();
        engine
            .create_process(&format!("\"{cmd}\" /c exit"), None)
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let first = loop {
            match engine.wait(0) {
                Wait::Running => assert!(std::time::Instant::now() < deadline, "no stop"),
                other => break other,
            }
        };
        let (process, exception) = (engine.process_id(), engine.log().exception);
        engine.terminate();
        assert_eq!(first, Wait::Break);
        assert!(process.is_some(), "stopped without a process");
        // The initial break itself, not left for later.
        assert!(exception.is_some_and(|e| exceptions::is_breakpoint(e.code)));
    }

    /// DbgEng refuses a file that expands a type a second time: Fennec's
    /// entries take the place of the engine's.
    #[test]
    fn the_adapted_unreal_natvis_is_one_that_dbgeng_loads() {
        let _one = ONE_ENGINE.lock().unwrap_or_else(|p| p.into_inner());
        let dir = tempfile::tempdir().unwrap();
        let unreal = dir.path().join("Unreal.natvis");
        std::fs::write(
            &unreal,
            r#"<?xml version="1.0" encoding="utf-8"?>
<AutoVisualizer xmlns="http://schemas.microsoft.com/vstudio/debugger/natvis/2010">
  <Type Name="TMapBase&lt;*,*,*,*&gt;">
    <DisplayString>Empty</DisplayString>
    <Expand><Item Name="[pairs]">Pairs</Item></Expand>
  </Type>
</AutoVisualizer>
"#,
        )
        .unwrap();
        let engine = Engine::load(Arc::new(Out::new(Box::new(std::io::sink())))).unwrap();
        let adapted = natvis::write_adapted(&unreal).unwrap();
        let loaded = engine.nvload(&adapted.to_string_lossy());
        std::fs::remove_file(&adapted).unwrap();
        assert_eq!(loaded, Ok(()));
        // The two would not load together.
        assert!(engine.nvload(&unreal.to_string_lossy()).is_err());
    }
}

//! The local named pipe between `fennec mcp` (client) and the running app
//! (server). One JSON line per request (`{"tool", "arguments"}`), one per
//! answer (`{"text", "isError"}`).
//!
//! Only the current user can use it: the pipe's DACL grants access to the
//! user's SID alone, remote clients are rejected, the first instance is
//! created with `FILE_FLAG_FIRST_PIPE_INSTANCE` (the app does not serve if
//! someone else holds the name), and the client checks that the server
//! process belongs to the same user before sending anything.

use crate::{ToolCaller, ToolOutcome};
use serde_json::{Value, json};
use std::io;

/// Environment variable naming another pipe (tests run their own).
pub const PIPE_ENV: &str = "FENNEC_MCP_PIPE";

/// Longest request line accepted by the server.
const MAX_REQUEST: u64 = 1024 * 1024;

/// What a tool call answers when no Fennec serves the pipe.
pub const NOT_RUNNING: &str = "Fennec is not reachable: start Fennec and turn on Settings > General > \"Allow external agents (MCP)\". Nothing was read.";

/// `\\.\pipe\fennec-mcp-<hash of the user SID>`, or `FENNEC_MCP_PIPE`.
pub fn pipe_name() -> String {
    if let Some(name) = std::env::var_os(PIPE_ENV).and_then(|v| v.into_string().ok())
        && !name.is_empty()
    {
        return name;
    }
    let user = sys::current_user_sid_string()
        .unwrap_or_else(|_| std::env::var("USERNAME").unwrap_or_else(|_| "user".into()));
    format!(r"\\.\pipe\fennec-mcp-{:016x}", fnv1a(user.as_bytes()))
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Why a call over the pipe failed.
#[derive(Debug)]
pub enum CallError {
    /// No server: Fennec is not running, or the setting is off.
    NotRunning,
    /// The pipe is served by a process of another user.
    NotOwner,
    Io(io::Error),
}

/// Runs a tool in the app at the other end of `pipe`.
pub fn call(pipe: &str, tool: &str, arguments: &Value) -> Result<ToolOutcome, CallError> {
    use std::io::{BufRead, BufReader, Write};
    let mut conn = sys::connect(pipe)?;
    let mut line = json!({ "tool": tool, "arguments": arguments }).to_string();
    line.push('\n');
    conn.write_all(line.as_bytes()).map_err(CallError::Io)?;
    let mut answer = String::new();
    BufReader::new(&conn)
        .read_line(&mut answer)
        .map_err(CallError::Io)?;
    if answer.is_empty() {
        return Err(CallError::Io(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "Fennec closed the connection",
        )));
    }
    let v: Value = serde_json::from_str(&answer)
        .map_err(|e| CallError::Io(io::Error::new(io::ErrorKind::InvalidData, e)))?;
    Ok(ToolOutcome {
        text: v["text"].as_str().unwrap_or_default().to_string(),
        is_error: v["isError"].as_bool().unwrap_or(true),
    })
}

/// [`ToolCaller`] of `fennec mcp`: each call opens the pipe, so Fennec can
/// start, stop or toggle the setting while the agent runs.
pub struct PipeCaller {
    pipe: String,
}

impl PipeCaller {
    pub fn new(pipe: String) -> Self {
        Self { pipe }
    }
}

impl ToolCaller for PipeCaller {
    fn call(&self, tool: &str, arguments: &Value) -> ToolOutcome {
        match call(&self.pipe, tool, arguments) {
            Ok(out) => out,
            Err(CallError::NotRunning) => ToolOutcome::error(NOT_RUNNING),
            Err(CallError::NotOwner) => ToolOutcome::error(
                "The Fennec pipe is served by a process of another user: refused.",
            ),
            Err(CallError::Io(e)) => ToolOutcome::error(format!("Talking to Fennec failed: {e}")),
        }
    }
}

/// Runs a tool call received by the server.
pub type Handler = dyn Fn(&str, &Value) -> ToolOutcome + Send + Sync;

/// Answers one connection: request lines until the client closes.
fn serve_connection<S>(conn: S, handler: &Handler)
where
    for<'a> &'a S: io::Read + io::Write,
{
    use std::io::{BufRead, BufReader, Read, Write};
    let mut reader = BufReader::new(&conn);
    loop {
        let mut line = String::new();
        match (&mut reader).take(MAX_REQUEST).read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let out = match serde_json::from_str::<Value>(&line) {
            Ok(req) => match req["tool"].as_str() {
                Some(tool) => {
                    let args = req.get("arguments").cloned().unwrap_or(json!({}));
                    handler(tool, &args)
                }
                None => ToolOutcome::error("bad request: no tool"),
            },
            Err(e) => ToolOutcome::error(format!("bad request: {e}")),
        };
        let mut answer = json!({ "text": out.text, "isError": out.is_error }).to_string();
        answer.push('\n');
        if (&conn).write_all(answer.as_bytes()).is_err() {
            return;
        }
    }
}

pub use sys::PipeServer;

#[cfg(windows)]
mod sys {
    use super::{CallError, Handler, serve_connection};
    use std::ffi::c_void;
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError,
        HANDLE, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        GetLengthSid, GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// Closes a handle on drop.
    struct Owned(HANDLE);

    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: the handle was opened by us and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    /// The user SID of `process` (a process handle), as bytes.
    fn process_user_sid(process: HANDLE) -> io::Result<Vec<u8>> {
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: valid process handle, out pointer to a local.
        if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = Owned(token);
        let mut len = 0u32;
        // SAFETY: size query with a null buffer.
        unsafe { GetTokenInformation(token.0, TokenUser, std::ptr::null_mut(), 0, &mut len) };
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        // u64 storage: TOKEN_USER needs pointer alignment.
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        // SAFETY: the buffer holds `len` bytes.
        if unsafe {
            GetTokenInformation(token.0, TokenUser, buf.as_mut_ptr().cast(), len, &mut len)
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: filled by GetTokenInformation(TokenUser) above; the SID
        // it points to lives in `buf`.
        let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        // SAFETY: a valid SID.
        let n = unsafe { GetLengthSid(sid) } as usize;
        // SAFETY: the SID is `n` bytes long, inside `buf`.
        Ok(unsafe { std::slice::from_raw_parts(sid.cast::<u8>(), n) }.to_vec())
    }

    fn current_user_sid() -> io::Result<Vec<u8>> {
        // SAFETY: pseudo handle, never closed.
        process_user_sid(unsafe { GetCurrentProcess() })
    }

    /// `S-1-5-21-...` of the current user.
    pub fn current_user_sid_string() -> io::Result<String> {
        let mut sid = current_user_sid()?;
        let mut out: *mut u16 = std::ptr::null_mut();
        // SAFETY: valid SID; `out` is freed with LocalFree below.
        if unsafe { ConvertSidToStringSidW(sid.as_mut_ptr().cast(), &mut out) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut len = 0;
        // SAFETY: a NUL-terminated string allocated by the call above.
        let s = unsafe {
            while *out.add(len) != 0 {
                len += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(out, len))
        };
        // SAFETY: allocated by ConvertSidToStringSidW.
        unsafe { LocalFree(out.cast()) };
        Ok(s)
    }

    /// A security descriptor granting everything to the current user only.
    struct Descriptor(*mut c_void);

    impl Drop for Descriptor {
        fn drop(&mut self) {
            // SAFETY: allocated by ConvertStringSecurityDescriptor...
            unsafe { LocalFree(self.0) };
        }
    }

    // SAFETY: an immutable, heap-allocated descriptor.
    unsafe impl Send for Descriptor {}
    unsafe impl Sync for Descriptor {}

    fn user_only_descriptor() -> io::Result<Descriptor> {
        let sddl = wide(&format!("D:P(A;;GA;;;{})", current_user_sid_string()?));
        let mut sd: *mut c_void = std::ptr::null_mut();
        // SAFETY: NUL-terminated string; `sd` is freed by `Descriptor`.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Descriptor(sd))
    }

    fn create_instance(name: &[u16], sd: &Descriptor, first: bool) -> io::Result<File> {
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: 0,
        };
        let open_mode = PIPE_ACCESS_DUPLEX
            | if first {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                0
            };
        // SAFETY: NUL-terminated name, valid attributes for the call.
        let h = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                open_mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                64 * 1024,
                64 * 1024,
                0,
                &attributes,
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a fresh handle, owned by the File from now on.
        Ok(unsafe { File::from_raw_handle(h as RawHandle) })
    }

    /// Waits for a client on `pipe` (blocking).
    fn accept(pipe: &File) -> io::Result<()> {
        // SAFETY: a pipe handle in blocking mode, no overlapped I/O.
        if unsafe { ConnectNamedPipe(pipe.as_raw_handle() as HANDLE, std::ptr::null_mut()) } != 0 {
            return Ok(());
        }
        // SAFETY: reads the thread's last error.
        if unsafe { GetLastError() } == ERROR_PIPE_CONNECTED {
            return Ok(());
        }
        Err(io::Error::last_os_error())
    }

    /// The pipe served by the app while external agents are allowed.
    /// Dropping it stops serving (calls in progress finish).
    pub struct PipeServer {
        name: String,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl PipeServer {
        /// Creates the pipe and serves it on a thread. Fails if the name is
        /// already taken (another Fennec, or a squatter).
        pub fn start(name: &str, handler: Arc<Handler>) -> io::Result<Self> {
            let sd = Arc::new(user_only_descriptor()?);
            let wide_name = wide(name);
            let mut listening = create_instance(&wide_name, &sd, true)?;
            let stop = Arc::new(AtomicBool::new(false));
            let flag = stop.clone();
            let thread = std::thread::Builder::new()
                .name("fennec-mcp-pipe".into())
                .spawn(move || {
                    loop {
                        let accepted = accept(&listening);
                        if flag.load(Ordering::Relaxed) {
                            return;
                        }
                        // The next instance exists before this one is handed
                        // over: the name is never free for someone else.
                        let next = match create_instance(&wide_name, &sd, false) {
                            Ok(n) => n,
                            Err(e) => {
                                log::warn!("mcp pipe: cannot create an instance: {e}");
                                return;
                            }
                        };
                        let conn = std::mem::replace(&mut listening, next);
                        if accepted.is_ok() {
                            let handler = handler.clone();
                            let _ = std::thread::Builder::new()
                                .name("fennec-mcp-call".into())
                                .spawn(move || serve_connection(conn, &*handler));
                        }
                    }
                })?;
            Ok(Self {
                name: name.to_string(),
                stop,
                thread: Some(thread),
            })
        }

        pub fn name(&self) -> &str {
            &self.name
        }
    }

    impl Drop for PipeServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            // Wakes the thread blocked in ConnectNamedPipe.
            let _ = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&self.name);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    /// Opens the pipe as a client and checks who serves it.
    pub fn connect(name: &str) -> Result<File, CallError> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let file = loop {
            let opened = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                // The server may only identify us, not act as us.
                .security_qos_flags(SECURITY_IDENTIFICATION)
                .open(name);
            match opened {
                Ok(f) => break f,
                Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) => {
                    return Err(CallError::NotRunning);
                }
                Err(e)
                    if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                        && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => return Err(CallError::Io(e)),
            }
        };
        let mut pid = 0u32;
        // SAFETY: a pipe client handle, out pointer to a local.
        if unsafe { GetNamedPipeServerProcessId(file.as_raw_handle() as HANDLE, &mut pid) } == 0 {
            return Err(CallError::Io(io::Error::last_os_error()));
        }
        // SAFETY: plain call; the handle is closed by `Owned`.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            return Err(CallError::NotOwner);
        }
        let process = Owned(process);
        match (process_user_sid(process.0), current_user_sid()) {
            (Ok(server), Ok(me)) if server == me => Ok(file),
            _ => Err(CallError::NotOwner),
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use super::{CallError, Handler};
    use std::io;
    use std::sync::Arc;

    pub fn current_user_sid_string() -> io::Result<String> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    /// Named pipes are Windows only: elsewhere nothing is served.
    pub struct PipeServer;

    impl PipeServer {
        pub fn start(_name: &str, _handler: Arc<Handler>) -> io::Result<Self> {
            Err(io::Error::from(io::ErrorKind::Unsupported))
        }

        pub fn name(&self) -> &str {
            ""
        }
    }

    pub fn connect(_name: &str) -> Result<std::fs::File, CallError> {
        Err(CallError::NotRunning)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn unique_name() -> String {
        static N: AtomicUsize = AtomicUsize::new(0);
        format!(
            r"\\.\pipe\fennec-mcp-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        )
    }

    fn echo() -> Arc<Handler> {
        Arc::new(|tool: &str, args: &Value| ToolOutcome::ok(format!("{tool} {args}")))
    }

    #[test]
    fn name_is_per_user_and_stable() {
        let a = pipe_name();
        assert!(a.starts_with(r"\\.\pipe\fennec-mcp-"));
        assert_eq!(a, pipe_name());
    }

    #[test]
    fn round_trip_and_several_clients() {
        let name = unique_name();
        let server = PipeServer::start(&name, echo()).unwrap();
        assert_eq!(server.name(), name);
        let out = call(&name, "problems", &json!({"tail": 3})).unwrap();
        assert_eq!(out, ToolOutcome::ok(r#"problems {"tail":3}"#));
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let name = name.clone();
                std::thread::spawn(move || call(&name, "outline", &json!({ "i": i })).unwrap())
            })
            .collect();
        for (i, t) in threads.into_iter().enumerate() {
            assert_eq!(t.join().unwrap().text, format!(r#"outline {{"i":{i}}}"#));
        }
    }

    #[test]
    fn no_server_is_not_running_and_the_caller_says_so() {
        let name = unique_name();
        assert!(matches!(
            call(&name, "problems", &json!({})),
            Err(CallError::NotRunning)
        ));
        let out = PipeCaller::new(name).call("problems", &json!({}));
        assert!(out.is_error);
        assert_eq!(out.text, NOT_RUNNING);
    }

    #[test]
    fn stopping_the_server_refuses_new_calls() {
        let name = unique_name();
        let server = PipeServer::start(&name, echo()).unwrap();
        assert!(call(&name, "list_projects", &json!({})).is_ok());
        drop(server);
        assert!(matches!(
            call(&name, "list_projects", &json!({})),
            Err(CallError::NotRunning)
        ));
    }

    #[test]
    fn a_taken_name_is_not_served_twice() {
        let name = unique_name();
        let _first = PipeServer::start(&name, echo()).unwrap();
        assert!(PipeServer::start(&name, echo()).is_err());
    }

    #[test]
    fn bad_requests_get_an_error_answer() {
        use std::io::{BufRead, BufReader, Write};
        let name = unique_name();
        let _server = PipeServer::start(&name, echo()).unwrap();
        let mut conn = sys::connect(&name).unwrap();
        conn.write_all(b"not json\n").unwrap();
        let mut line = String::new();
        BufReader::new(&conn).read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["isError"], true);
    }
}

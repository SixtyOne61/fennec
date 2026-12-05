//! `llama-server` processes ([ADR-0008](../../../docs/adr/0008-local-llama-server-process.md)):
//! one per model, launched by the first request, killed after an idle delay.
//!
//! A [`ModelServer`] is the handle of one role (embeddings now, the LLM in
//! 3b). [`ModelServer::ensure`] launches the process if needed and waits
//! until it answers `/health`; requests go through [`ModelServer::post`],
//! which keeps it alive. The process listens on `127.0.0.1` only, on a free
//! port, with a random key passed in a file; it sits in a Job Object killed
//! with Fennec. GPU placement is left to `llama-server` (`--fit`), at each
//! launch, from the VRAM free at that moment.

use crate::layout::AiDir;
use fennec_core::CommandSpec;
use fennec_runner::{ProcessEvent, ProcessHandle};
use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What a server is for: its flags and its name in logs and key files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Role {
    Embeddings,
    /// The explanation model (3b).
    Llm,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Embeddings => "embeddings",
            Role::Llm => "llm",
        }
    }

    /// Flags of the role (ticket 01): few slots, since more do not speed
    /// embedding up but multiply VRAM; a physical batch that holds a whole
    /// chunk (2,048 tokens).
    fn flags(self) -> &'static [&'static str] {
        match self {
            Role::Embeddings => &[
                "--embedding",
                "--pooling",
                "mean",
                "--parallel",
                "2",
                "-b",
                "2048",
                "-ub",
                "2048",
                "-c",
                "4096",
            ],
            // One answer at a time; a context of the 8k token budget plus
            // the answer; thinking off; no prompt cache (it would keep up
            // to 8 GB of RAM, and no history is kept): ticket 09.
            Role::Llm => &[
                "--parallel",
                "1",
                "-c",
                "10240",
                "--reasoning",
                "off",
                "--cache-ram",
                "0",
            ],
        }
    }
}

/// The command line of `llama-server`. GPU placement is the server's own
/// fit (`--fit on --fit-target`); `-ngl` is never set, as it disables the
/// fit. The key is in a file: the command line is visible to every process.
pub fn server_args(
    role: Role,
    model: &Path,
    port: u16,
    key_file: &Path,
    vram_margin_mb: u32,
) -> Vec<String> {
    let mut args: Vec<String> = [
        "-m",
        &model.to_string_lossy(),
        "--host",
        "127.0.0.1",
        "--port",
        &port.to_string(),
        "--api-key-file",
        &key_file.to_string_lossy(),
        "--fit",
        "on",
        "--fit-target",
        &vram_margin_mb.to_string(),
        "--no-webui",
        "--offline",
        "--log-colors",
        "off",
        // Level 4 logs the fit: memory seen, margin kept, layers on the GPU.
        "-lv",
        "4",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    args.extend(role.flags().iter().map(|s| s.to_string()));
    args
}

/// Settings of a server, applied at the next launch (the idle delay at once).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerOptions {
    /// Kill after this long without a request; `None` = never.
    pub idle_unload: Option<Duration>,
    pub vram_margin_mb: u32,
    /// Longest wait for `/health` after a launch (model load).
    pub ready_timeout: Duration,
}

impl Default for ServerOptions {
    fn default() -> Self {
        Self {
            idle_unload: Some(Duration::from_secs(5 * 60)),
            vram_margin_mb: 1536,
            ready_timeout: Duration::from_secs(180),
        }
    }
}

impl ServerOptions {
    /// From the module's settings, for the embedding role:
    /// `idle_unload_minutes` 0 means never.
    pub fn from_settings(options: &crate::AiOptions) -> Self {
        Self::for_role(Role::Embeddings, options)
    }

    /// From the module's settings, for `role`: each role has its own idle
    /// delay (`idle_unload_minutes` for the embeddings,
    /// `llm_idle_unload_minutes` for the LLM); 0 means never.
    pub fn for_role(role: Role, options: &crate::AiOptions) -> Self {
        let minutes = match role {
            Role::Embeddings => options.idle_unload_minutes,
            Role::Llm => options.llm_idle_unload_minutes,
        };
        Self {
            idle_unload: (minutes > 0).then(|| Duration::from_secs(u64::from(minutes) * 60)),
            vram_margin_mb: options.vram_margin_mb,
            ..Self::default()
        }
    }
}

/// State of a server as the status bar shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ServerState {
    Stopped,
    Loading,
    Ready,
    Failed { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerEvent {
    State(Role, ServerState),
    /// A line of the server output, for the Fennec log.
    Log(Role, String),
    /// The process is gone (killed or crashed): files it held can be deleted.
    Exited(Role),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuntimeError {
    #[error("the AI model is not downloaded")]
    NotInstalled,
    #[error("cannot start the AI server: {0}")]
    Launch(String),
    #[error("the AI server stopped: {0}")]
    Exited(String),
    #[error("the AI server did not get ready in {0} s")]
    Timeout(u64),
    #[error("the AI server was stopped")]
    Stopped,
    #[error("AI request failed: {0}")]
    Request(String),
}

/// Where a ready server listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub base_url: String,
    pub api_key: String,
}

/// Finds the server binary and the model, `None` when not installed.
pub type Locate = dyn Fn() -> Option<(PathBuf, PathBuf)> + Send + Sync;
type OnEvent = dyn Fn(ServerEvent) + Send + Sync;

/// Lines of server output kept to explain a failed launch.
const TAIL_LINES: usize = 12;

struct Running {
    id: u64,
    handle: ProcessHandle,
    endpoint: Endpoint,
    key_file: PathBuf,
    ready: bool,
    last_used: Instant,
}

struct Shared {
    role: Role,
    dir: AiDir,
    locate: Box<Locate>,
    options: Mutex<ServerOptions>,
    running: Mutex<Option<Running>>,
    /// Serializes launches: concurrent first requests wait for one load.
    launching: Mutex<()>,
    next_id: AtomicU64,
    in_flight: AtomicUsize,
    on_event: Box<OnEvent>,
    http: reqwest::blocking::Client,
}

/// The `llama-server` of one role. Cloning shares it.
#[derive(Clone)]
pub struct ModelServer(Arc<Shared>);

impl ModelServer {
    pub fn new(
        role: Role,
        dir: AiDir,
        locate: impl Fn() -> Option<(PathBuf, PathBuf)> + Send + Sync + 'static,
        options: ServerOptions,
        on_event: impl Fn(ServerEvent) + Send + Sync + 'static,
    ) -> Self {
        let http = crate::download::local_client().expect("HTTP client");
        Self(Arc::new(Shared {
            role,
            dir,
            locate: Box::new(locate),
            options: Mutex::new(options),
            running: Mutex::new(None),
            launching: Mutex::new(()),
            next_id: AtomicU64::new(1),
            in_flight: AtomicUsize::new(0),
            on_event: Box::new(on_event),
            http,
        }))
    }

    /// The embedding server of the pinned build and model in `dir`.
    pub fn embeddings(
        dir: AiDir,
        options: ServerOptions,
        on_event: impl Fn(ServerEvent) + Send + Sync + 'static,
    ) -> Self {
        let locate_dir = dir.clone();
        Self::new(
            Role::Embeddings,
            dir,
            move || {
                let exe = locate_dir.server_exe(&crate::LLAMA_SERVER)?;
                let model = &crate::EMBEDDING_MODEL;
                locate_dir
                    .is_installed(model)
                    .then(|| (exe, locate_dir.installed_path(model)))
            },
            options,
            on_event,
        )
    }

    /// The explanation server of the pinned build and model in `dir`.
    pub fn llm(
        dir: AiDir,
        options: ServerOptions,
        on_event: impl Fn(ServerEvent) + Send + Sync + 'static,
    ) -> Self {
        let locate_dir = dir.clone();
        Self::new(
            Role::Llm,
            dir,
            move || {
                let exe = locate_dir.server_exe(&crate::LLAMA_SERVER)?;
                let model = &crate::LLM_MODEL;
                locate_dir
                    .is_installed(model)
                    .then(|| (exe, locate_dir.installed_path(model)))
            },
            options,
            on_event,
        )
    }

    pub fn role(&self) -> Role {
        self.0.role
    }

    /// Marks a request in flight, for one that does not go through
    /// [`ModelServer::post`] (a stream): the idle unload waits for it, and
    /// its end counts as a use.
    pub fn request_guard(&self) -> RequestGuard {
        self.0.in_flight.fetch_add(1, Ordering::SeqCst);
        RequestGuard(self.0.clone())
    }

    pub fn set_options(&self, options: ServerOptions) {
        *self.0.options.lock().expect("server options") = options;
    }

    /// Whether a process is up (loading or ready).
    pub fn is_running(&self) -> bool {
        self.0
            .running
            .lock()
            .expect("server")
            .as_ref()
            .is_some_and(|r| r.handle.is_running())
    }

    /// What the process is doing now: not started, loading the model or
    /// ready. A failure is only reported through events.
    pub fn state(&self) -> ServerState {
        match self.0.running.lock().expect("server").as_ref() {
            Some(r) if r.handle.is_running() => {
                if r.ready {
                    ServerState::Ready
                } else {
                    ServerState::Loading
                }
            }
            _ => ServerState::Stopped,
        }
    }

    /// Kills the process, if any (idle unload, project closed, option off,
    /// the user's Stop in the status bar).
    pub fn stop(&self) {
        if let Some(r) = self.0.running.lock().expect("server").as_ref() {
            r.handle.kill();
        }
    }

    /// Kills the process only if it is ready and no request is in flight
    /// (a build or a Play starts and the GPU is needed): an answer being
    /// streamed is not cut, a launch being waited for is not either. Returns
    /// whether it was stopped. A request arriving later launches it again.
    pub fn stop_if_idle(&self) -> bool {
        let running = self.0.running.lock().expect("server");
        match running.as_ref() {
            Some(r)
                if r.ready
                    && r.handle.is_running()
                    && self.0.in_flight.load(Ordering::SeqCst) == 0 =>
            {
                r.handle.kill();
                true
            }
            _ => false,
        }
    }

    /// Launches the server if needed and waits until it is ready.
    pub fn ensure(&self) -> Result<Endpoint, RuntimeError> {
        if let Some(e) = self.ready_endpoint() {
            return Ok(e);
        }
        let _launch = self.0.launching.lock().expect("server launch");
        // Another caller may have launched it while this one waited.
        if let Some(e) = self.ready_endpoint() {
            return Ok(e);
        }
        let result = launch(&self.0);
        match &result {
            Ok(_) => emit_state(&self.0, ServerState::Ready),
            Err(RuntimeError::Stopped) => emit_state(&self.0, ServerState::Stopped),
            Err(e) => emit_state(
                &self.0,
                ServerState::Failed {
                    reason: e.to_string(),
                },
            ),
        }
        result
    }

    /// POSTs `body` to `path` (e.g. `/v1/embeddings`), launching the server
    /// first if needed. A crashed server is reported here and relaunched by
    /// the next request.
    pub fn post(&self, path: &str, body: &Value, timeout: Duration) -> Result<Value, RuntimeError> {
        let endpoint = self.ensure()?;
        self.0.in_flight.fetch_add(1, Ordering::SeqCst);
        let result = self
            .0
            .http
            .post(format!("{}{path}", endpoint.base_url))
            .bearer_auth(&endpoint.api_key)
            .json(body)
            .timeout(timeout)
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.json::<Value>());
        self.touch();
        self.0.in_flight.fetch_sub(1, Ordering::SeqCst);
        result.map_err(|e| {
            // A dropped connection is usually the process dying: it is seen
            // gone a moment later.
            if !e.is_status() {
                let deadline = Instant::now() + Duration::from_secs(1);
                while self.is_running() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            if self.is_running() {
                RuntimeError::Request(e.to_string())
            } else {
                RuntimeError::Exited(e.to_string())
            }
        })
    }

    /// Embeds `inputs` (already prompted), in order: one vector each.
    pub fn embed(&self, inputs: &[String]) -> Result<Vec<Vec<f32>>, RuntimeError> {
        let body = serde_json::json!({ "input": inputs, "encoding_format": "float" });
        let reply = self.post("/v1/embeddings", &body, Duration::from_secs(300))?;
        let bad = || RuntimeError::Request("unexpected embeddings reply".into());
        let mut rows: Vec<(usize, Vec<f32>)> = reply["data"]
            .as_array()
            .ok_or_else(bad)?
            .iter()
            .map(|d| {
                let index = d["index"].as_u64().ok_or_else(bad)? as usize;
                let v = d["embedding"]
                    .as_array()
                    .ok_or_else(bad)?
                    .iter()
                    .map(|x| x.as_f64().map(|f| f as f32).ok_or_else(bad))
                    .collect::<Result<Vec<f32>, _>>()?;
                Ok((index, v))
            })
            .collect::<Result<_, RuntimeError>>()?;
        if rows.len() != inputs.len() {
            return Err(bad());
        }
        rows.sort_by_key(|r| r.0);
        Ok(rows.into_iter().map(|r| r.1).collect())
    }

    fn ready_endpoint(&self) -> Option<Endpoint> {
        let mut running = self.0.running.lock().expect("server");
        let r = running.as_mut()?;
        if !(r.ready && r.handle.is_running()) {
            return None;
        }
        r.last_used = Instant::now();
        Some(r.endpoint.clone())
    }

    fn touch(&self) {
        if let Some(r) = self.0.running.lock().expect("server").as_mut() {
            r.last_used = Instant::now();
        }
    }
}

/// A request in flight; see [`ModelServer::request_guard`].
pub struct RequestGuard(Arc<Shared>);

impl Drop for RequestGuard {
    fn drop(&mut self) {
        if let Some(r) = self.0.running.lock().expect("server").as_mut() {
            r.last_used = Instant::now();
        }
        self.0.in_flight.fetch_sub(1, Ordering::SeqCst);
    }
}

fn emit_state(shared: &Shared, state: ServerState) {
    (shared.on_event)(ServerEvent::State(shared.role, state));
}

fn launch(shared: &Arc<Shared>) -> Result<Endpoint, RuntimeError> {
    let (exe, model) = (shared.locate)().ok_or(RuntimeError::NotInstalled)?;
    emit_state(shared, ServerState::Loading);
    let options = *shared.options.lock().expect("server options");
    let id = shared.next_id.fetch_add(1, Ordering::SeqCst);
    let run_dir = shared.dir.root().join("run");
    let launch_err = |e: std::io::Error| RuntimeError::Launch(e.to_string());
    fs::create_dir_all(&run_dir).map_err(launch_err)?;
    let key = random_key().map_err(RuntimeError::Launch)?;
    let key_file = run_dir.join(format!("{}-{id}.key", shared.role.name()));
    fs::write(&key_file, &key).map_err(launch_err)?;
    let port = free_port().map_err(launch_err)?;

    let mut spec = CommandSpec::new(&exe, exe.parent().unwrap_or(Path::new(".")));
    spec.args = server_args(shared.role, &model, port, &key_file, options.vram_margin_mb);
    spec.kill_on_exit = true;
    spec.hide_window = true;

    let tail = Arc::new(Mutex::new(VecDeque::with_capacity(TAIL_LINES)));
    let sink_tail = tail.clone();
    // How the process ended, once it has: `Some(killed)`.
    let ended = Arc::new(Mutex::new(None::<bool>));
    let sink_ended = ended.clone();
    let weak = Arc::downgrade(shared);
    let handle = fennec_runner::spawn(&spec, move |event| {
        let Some(shared) = weak.upgrade() else { return };
        match event {
            ProcessEvent::Line { text, .. } => {
                let mut t = sink_tail.lock().expect("server tail");
                if t.len() == TAIL_LINES {
                    t.pop_front();
                }
                t.push_back(text.clone());
                drop(t);
                if is_notable(&text) {
                    (shared.on_event)(ServerEvent::Log(shared.role, text));
                }
            }
            ProcessEvent::Exited { code, killed } => {
                *sink_ended.lock().expect("server end") = Some(killed);
                on_exit(&shared, id, code, killed);
            }
        }
    })
    .map_err(|e| {
        let _ = fs::remove_file(&key_file);
        launch_err(e)
    })?;

    let endpoint = Endpoint {
        base_url: format!("http://127.0.0.1:{port}"),
        api_key: key,
    };
    *shared.running.lock().expect("server") = Some(Running {
        id,
        handle: handle.clone(),
        endpoint: endpoint.clone(),
        key_file,
        ready: false,
        last_used: Instant::now(),
    });

    let started = Instant::now();
    loop {
        if !handle.is_running() {
            // The exit event follows the end of the output by a moment.
            let deadline = Instant::now() + Duration::from_secs(3);
            let killed = loop {
                if let Some(k) = *ended.lock().expect("server end") {
                    break k;
                }
                if Instant::now() >= deadline {
                    break false;
                }
                std::thread::sleep(Duration::from_millis(10));
            };
            if killed {
                return Err(RuntimeError::Stopped);
            }
            let tail = tail.lock().expect("server tail");
            let last: Vec<&str> = tail
                .iter()
                .rev()
                .take(3)
                .rev()
                .map(String::as_str)
                .collect();
            return Err(RuntimeError::Exited(if last.is_empty() {
                "no output".into()
            } else {
                last.join(" | ")
            }));
        }
        let health = shared
            .http
            .get(format!("{}/health", endpoint.base_url))
            .timeout(Duration::from_secs(2))
            .send();
        if health.is_ok_and(|r| r.status().is_success()) {
            break;
        }
        if started.elapsed() >= options.ready_timeout {
            handle.kill();
            return Err(RuntimeError::Timeout(options.ready_timeout.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    {
        let mut running = shared.running.lock().expect("server");
        match running.as_mut() {
            Some(r) if r.id == id => {
                r.ready = true;
                r.last_used = Instant::now();
            }
            _ => return Err(RuntimeError::Stopped),
        }
    }
    let watchdog = Arc::downgrade(shared);
    std::thread::Builder::new()
        .name(format!("fennec-ai-idle-{}", shared.role.name()))
        .spawn(move || idle_watchdog(watchdog, id))
        .map_err(launch_err)?;
    Ok(endpoint)
}

/// Kills the server after the idle delay without a request; ends with it.
fn idle_watchdog(shared: std::sync::Weak<Shared>, id: u64) {
    loop {
        let Some(shared) = shared.upgrade() else {
            return;
        };
        let idle = shared.options.lock().expect("server options").idle_unload;
        let poll = idle.map_or(Duration::from_secs(2), |d| {
            (d / 4).clamp(Duration::from_millis(20), Duration::from_secs(2))
        });
        {
            let running = shared.running.lock().expect("server");
            let Some(r) = running.as_ref().filter(|r| r.id == id) else {
                return;
            };
            if !r.handle.is_running() {
                return;
            }
            let busy = shared.in_flight.load(Ordering::SeqCst) > 0;
            if let Some(idle) = idle
                && !busy
                && r.last_used.elapsed() >= idle
            {
                r.handle.kill();
                return;
            }
        }
        drop(shared);
        std::thread::sleep(poll);
    }
}

fn on_exit(shared: &Shared, id: u64, code: Option<i32>, killed: bool) {
    let was = {
        let mut running = shared.running.lock().expect("server");
        match running.as_ref() {
            Some(r) if r.id == id => running.take(),
            _ => None,
        }
    };
    let Some(was) = was else {
        (shared.on_event)(ServerEvent::Exited(shared.role));
        return;
    };
    let _ = fs::remove_file(&was.key_file);
    // A failed launch is reported by `ensure`; here only a server that was
    // ready: stopped on purpose, or crashed.
    if was.ready {
        let state = if killed {
            ServerState::Stopped
        } else {
            ServerState::Failed {
                reason: RuntimeError::Exited(match code {
                    Some(c) => format!("exit code {c}"),
                    None => "no exit code".into(),
                })
                .to_string(),
            }
        };
        emit_state(shared, state);
    }
    (shared.on_event)(ServerEvent::Exited(shared.role));
}

/// Lines of the server output worth the Fennec log: the GPU fit (devices,
/// memory, layers placed) and errors. The rest (per-request lines, model
/// metadata) stays in the tail kept to explain a failed launch.
pub fn is_notable(line: &str) -> bool {
    const MARKS: [&str; 8] = [
        "common_fit",
        "common_params_fit",
        "device_info",
        "MiB free",
        "memory_breakdown",
        "offloaded",
        " E ",
        "error",
    ];
    MARKS.iter().any(|m| line.contains(m))
}

/// A port free right now on the loopback interface.
fn free_port() -> std::io::Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

/// 32 random bytes, hex.
fn random_key() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Deletes key files left by a Fennec that did not exit cleanly.
pub fn clear_stale_keys(dir: &AiDir) {
    let _ = fs::remove_dir_all(dir.root().join("run"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_leaves_gpu_placement_to_the_fit() {
        let args = server_args(
            Role::Embeddings,
            Path::new(r"C:\ai\models\m.gguf"),
            51234,
            Path::new(r"C:\ai\run\embeddings-1.key"),
            2048,
        );
        let joined = args.join(" ");
        assert!(joined.contains(r"-m C:\ai\models\m.gguf"));
        assert!(joined.contains("--host 127.0.0.1 --port 51234"));
        assert!(joined.contains(r"--api-key-file C:\ai\run\embeddings-1.key"));
        assert!(joined.contains("--fit on --fit-target 2048"));
        assert!(
            joined.contains("--embedding --pooling mean --parallel 2 -b 2048 -ub 2048 -c 4096")
        );
        for forbidden in ["-ngl", "--n-gpu-layers", "--gpu-layers", "--api-key "] {
            assert!(!joined.contains(forbidden), "{forbidden} in {joined}");
        }
        assert!(!args.iter().any(|a| a == "--api-key"));
    }

    #[test]
    fn only_the_fit_and_errors_reach_the_log() {
        for line in [
            "0.00.370.504 I cmn  common_param:   - Vulkan0 : NVIDIA GeForce RTX 4060 Ti (7949 MiB, 7181 MiB free)",
            "0.01.301.035 I common_params_fit_impl: will leave 6694 >= 1536 MiB of free device memory, no changes needed",
            "0.01.982.898 I load_tensors: offloaded 25/25 layers to GPU",
            "0.00.100.000 E srv  load_model: failed to load model",
        ] {
            assert!(is_notable(line), "{line}");
        }
        for line in [
            "0.02.508.684 I slot       select: id  0 | task -1 | selected slot by LRU",
            "0.01.609.360 W load: control-looking token:     50 '<|tool_response>' was not control-type",
            "0.01.479.631 I load:   - 1 ('<eos>')",
        ] {
            assert!(!is_notable(line), "{line}");
        }
    }

    #[test]
    fn options_come_from_the_settings() {
        let mut s = crate::AiOptions::default();
        let o = ServerOptions::from_settings(&s);
        assert_eq!(o.idle_unload, Some(Duration::from_secs(300)));
        assert_eq!(o.vram_margin_mb, 1536);
        s.idle_unload_minutes = 0;
        s.vram_margin_mb = 512;
        let o = ServerOptions::from_settings(&s);
        assert_eq!(o.idle_unload, None);
        assert_eq!(o.vram_margin_mb, 512);
    }

    #[test]
    fn each_role_has_its_own_idle_delay() {
        let mut s = crate::AiOptions::default();
        assert_eq!(
            ServerOptions::for_role(Role::Embeddings, &s).idle_unload,
            Some(Duration::from_secs(300))
        );
        assert_eq!(
            ServerOptions::for_role(Role::Llm, &s).idle_unload,
            Some(Duration::from_secs(120))
        );
        s.llm_idle_unload_minutes = 0;
        assert_eq!(ServerOptions::for_role(Role::Llm, &s).idle_unload, None);
        assert!(
            ServerOptions::for_role(Role::Embeddings, &s)
                .idle_unload
                .is_some()
        );
    }

    #[test]
    fn keys_are_random_and_ports_free() {
        let (a, b) = (random_key().unwrap(), random_key().unwrap());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        assert!(free_port().unwrap() > 0);
    }
}

//! Client for the PythonScriptPlugin "remote execution" protocol (ADR-0004).
//!
//! Discovery: JSON `ping` messages to the UDP multicast group; editors answer
//! `pong` with their project root. Commands: we announce a local TCP port with
//! `open_connection`, the editor connects to it, we send `command` and read
//! `command_result`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use socket2::{Domain, Protocol, SockAddr, Socket, Type};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const GROUP: Ipv4Addr = Ipv4Addr::new(239, 0, 0, 1);
const PORT: u16 = 6766;
const BIND: Ipv4Addr = Ipv4Addr::LOCALHOST;
const NODE_TIMEOUT: Duration = Duration::from_secs(5);
const PING_EVERY: Duration = Duration::from_secs(1);

/// Editor flags that enable remote execution without touching the project.
pub fn launch_args() -> Vec<String> {
    vec![
        "-EnablePlugins=PythonScriptPlugin".into(),
        "-ini:Engine:[/Script/PythonScriptPlugin.PythonScriptPluginSettings]:bRemoteExecution=True"
            .into(),
    ]
}

#[derive(Debug, thiserror::Error)]
pub enum RemoteError {
    #[error("no running editor found for this project")]
    NotFound,
    #[error("the editor did not connect back in time")]
    Timeout,
    #[error("python error in the editor: {0}")]
    Python(String),
    #[error("invalid response from the editor")]
    Protocol,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub node_id: String,
    #[serde(default)]
    pub engine_version: String,
    #[serde(default)]
    pub project_root: Option<PathBuf>,
    #[serde(default)]
    pub project_name: Option<String>,
}

fn message(kind: &str, source: &str, dest: Option<&str>, data: Option<Value>) -> Vec<u8> {
    let mut m = json!({ "version": 1, "magic": "ue_py", "type": kind, "source": source });
    if let Some(d) = dest {
        m["dest"] = Value::from(d);
    }
    if let Some(d) = data {
        m["data"] = d;
    }
    serde_json::to_vec(&m).expect("json")
}

fn parse(bytes: &[u8]) -> Option<Value> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    (v["version"] == 1 && v["magic"] == "ue_py").then_some(v)
}

fn random_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let s = std::collections::hash_map::RandomState::new();
    let mut a = s.build_hasher();
    a.write_u128(Instant::now().elapsed().as_nanos() ^ u128::from(std::process::id()));
    let mut b = s.build_hasher();
    b.write_u64(a.finish());
    format!("{:016x}{:016x}", a.finish(), b.finish())
}

fn same_dir(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        let s = s.trim_end_matches('/').to_string();
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    n(a) == n(b)
}

fn multicast_socket() -> std::io::Result<UdpSocket> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    #[cfg(unix)]
    s.set_reuse_port(true)?;
    // Windows binds to the adapter address; Unix must bind to the group/any
    // address to receive multicast.
    let bind = if cfg!(windows) {
        BIND
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    s.bind(&SockAddr::from(SocketAddrV4::new(bind, PORT)))?;
    s.set_multicast_loop_v4(true)?;
    s.set_multicast_ttl_v4(0)?;
    s.set_multicast_if_v4(&BIND)?;
    s.join_multicast_v4(&GROUP, &BIND)?;
    s.set_read_timeout(Some(Duration::from_millis(100)))?;
    Ok(s.into())
}

struct Shared {
    nodes: Mutex<HashMap<String, (Node, Instant)>>,
    running: AtomicBool,
}

/// Background discovery of running editors. Dropping it stops the thread.
pub struct RemoteExecution {
    id: String,
    socket: UdpSocket,
    shared: Arc<Shared>,
}

impl RemoteExecution {
    pub fn start() -> std::io::Result<Self> {
        let socket = multicast_socket()?;
        let id = random_id();
        let shared = Arc::new(Shared {
            nodes: Mutex::new(HashMap::new()),
            running: AtomicBool::new(true),
        });
        let (sock, sh, me) = (socket.try_clone()?, shared.clone(), id.clone());
        std::thread::Builder::new()
            .name("fennec-remote-discovery".into())
            .spawn(move || {
                let group = SocketAddrV4::new(GROUP, PORT);
                let mut last_ping = Instant::now() - PING_EVERY;
                let mut buf = vec![0u8; 64 * 1024];
                while sh.running.load(Ordering::Relaxed) {
                    if last_ping.elapsed() >= PING_EVERY {
                        let _ = sock.send_to(&message("ping", &me, None, None), group);
                        last_ping = Instant::now();
                    }
                    if let Ok(n) = sock.recv(&mut buf)
                        && let Some(v) = parse(&buf[..n])
                        && v["type"] == "pong"
                        && v["dest"] == me.as_str()
                    {
                        let mut data = v["data"].clone();
                        data["node_id"] = v["source"].clone();
                        if let Ok(node) = serde_json::from_value::<Node>(data) {
                            sh.nodes
                                .lock()
                                .expect("nodes")
                                .insert(node.node_id.clone(), (node, Instant::now()));
                        }
                    }
                    sh.nodes
                        .lock()
                        .expect("nodes")
                        .retain(|_, (_, seen)| seen.elapsed() < NODE_TIMEOUT);
                }
            })?;
        Ok(Self { id, socket, shared })
    }

    /// Editors seen in the last few seconds.
    pub fn nodes(&self) -> Vec<Node> {
        self.shared
            .nodes
            .lock()
            .expect("nodes")
            .values()
            .map(|(n, _)| n.clone())
            .collect()
    }

    pub fn node_for_project(&self, project_root: &Path) -> Option<Node> {
        self.nodes().into_iter().find(|n| {
            n.project_root
                .as_deref()
                .is_some_and(|r| same_dir(r, project_root))
        })
    }

    /// Runs Python in the editor of `project_root` and returns its printed output.
    pub fn run(&self, project_root: &Path, python: &str) -> Result<String, RemoteError> {
        let node = self
            .node_for_project(project_root)
            .ok_or(RemoteError::NotFound)?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let group = SocketAddrV4::new(GROUP, PORT);
        let open = message(
            "open_connection",
            &self.id,
            Some(&node.node_id),
            Some(json!({ "command_ip": "127.0.0.1", "command_port": port })),
        );

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut last_open = Instant::now() - PING_EVERY;
        let mut stream = loop {
            if last_open.elapsed() >= PING_EVERY {
                self.socket.send_to(&open, group)?;
                last_open = Instant::now();
            }
            match listener.accept() {
                Ok((s, _)) => break s,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() > deadline {
                        return Err(RemoteError::Timeout);
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => return Err(e.into()),
            }
        };
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;

        let cmd = message(
            "command",
            &self.id,
            Some(&node.node_id),
            Some(json!({ "command": python, "unattended": true, "exec_mode": "ExecuteFile" })),
        );
        stream.write_all(&cmd)?;

        // Read until the bytes form one complete JSON message.
        let mut data = Vec::new();
        let mut buf = [0u8; 8192];
        let result = loop {
            let n = stream.read(&mut buf)?;
            if n == 0 {
                return Err(RemoteError::Protocol);
            }
            data.extend_from_slice(&buf[..n]);
            if let Some(v) = parse(&data) {
                break v;
            }
        };
        let _ = self.socket.send_to(
            &message("close_connection", &self.id, Some(&node.node_id), None),
            group,
        );

        let d = &result["data"];
        let output: String = d["output"]
            .as_array()
            .map(|a| a.iter().filter_map(|o| o["output"].as_str()).collect())
            .unwrap_or_default();
        if d["success"].as_bool() == Some(true) {
            Ok(output.trim_end().to_string())
        } else {
            Err(RemoteError::Python(
                d["result"].as_str().unwrap_or(&output).to_string(),
            ))
        }
    }

    pub fn open_asset(&self, project_root: &Path, asset_path: &str) -> Result<(), RemoteError> {
        let out = self.run(project_root, &open_asset_script(asset_path))?;
        if out.ends_with("True") {
            Ok(())
        } else {
            Err(RemoteError::Python(out))
        }
    }

    pub fn live_coding_compile(&self, project_root: &Path) -> Result<(), RemoteError> {
        self.run(
            project_root,
            "import unreal\nunreal.SystemLibrary.execute_console_command(None, 'LiveCoding.Compile')\n",
        )
        .map(|_| ())
    }

    /// Process id of the editor, used to bring its window to the front.
    pub fn editor_pid(&self, project_root: &Path) -> Result<u32, RemoteError> {
        let out = self.run(project_root, "import os\nprint(os.getpid())\n")?;
        out.trim().parse().map_err(|_| RemoteError::Protocol)
    }
}

impl Drop for RemoteExecution {
    fn drop(&mut self) {
        self.shared.running.store(false, Ordering::Relaxed);
    }
}

/// Python that opens `asset_path` (`/Game/X` or `/Game/X.X_C`) in its editor.
pub fn open_asset_script(asset_path: &str) -> String {
    // Object paths of generated classes end in `_C`; the asset is the package.
    let package = asset_path.split(['.', ':']).next().unwrap_or(asset_path);
    let literal = serde_json::to_string(package).expect("json string");
    format!(
        "import unreal\n\
         a = unreal.load_asset({literal})\n\
         print(bool(a) and unreal.get_editor_subsystem(unreal.AssetEditorSubsystem).open_editor_for_assets([a]))\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_shape_matches_protocol() {
        let m: Value = serde_json::from_slice(&message("ping", "me", None, None)).unwrap();
        assert_eq!(
            m,
            json!({ "version": 1, "magic": "ue_py", "type": "ping", "source": "me" })
        );
        let m: Value =
            serde_json::from_slice(&message("command", "me", Some("ed"), Some(json!({"a":1}))))
                .unwrap();
        assert_eq!(m["dest"], "ed");
        assert_eq!(m["data"]["a"], 1);
        assert!(parse(br#"{"version":2,"magic":"ue_py"}"#).is_none());
    }

    #[test]
    fn pong_payload_parses_into_node() {
        let data = json!({
            "user": "u", "machine": "m", "engine_version": "5.7.4-51494982+++UE5+Release-5.7",
            "engine_root": "C:/UE/Engine/", "project_root": "C:/Projects/Sandbox/", "project_name": "Sandbox",
            "node_id": "12ACA08A43C6B4E798D96AA51F1B120F"
        });
        let n: Node = serde_json::from_value(data).unwrap();
        assert_eq!(n.project_name.as_deref(), Some("Sandbox"));
        assert!(
            same_dir(
                n.project_root.as_deref().unwrap(),
                Path::new(r"C:\Projects\Sandbox")
            ) || !cfg!(windows)
        );
    }

    #[test]
    fn open_asset_script_escapes_and_strips_object_suffix() {
        let s = open_asset_script("/Game/BP/BP_Enemy.BP_Enemy_C");
        assert!(s.contains(r#"load_asset("/Game/BP/BP_Enemy")"#));
        let evil = open_asset_script("/Game/x\")\nimport os");
        assert!(evil.contains(r#"load_asset("/Game/x\")\nimport os")"#));
    }

    #[test]
    fn launch_args_enable_plugin_and_setting() {
        let a = launch_args();
        assert!(a[0].contains("PythonScriptPlugin"));
        assert!(a[1].ends_with("bRemoteExecution=True"));
    }
}

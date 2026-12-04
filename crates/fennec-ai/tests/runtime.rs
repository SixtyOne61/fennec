//! `ModelServer` against a fake `llama-server` (no model, no GPU).

use fennec_ai::{AiDir, ModelServer, Role, RuntimeError, ServerEvent, ServerOptions, ServerState};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FAKE: &str = env!("CARGO_BIN_EXE_fake-llama-server");

struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    model: PathBuf,
    server: ModelServer,
    events: Arc<Mutex<Vec<ServerEvent>>>,
}

fn fixture(mode: &str, idle: Option<Duration>) -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("ai");
    let model = tmp.path().join("model.gguf");
    std::fs::write(&model, mode).unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    let m = model.clone();
    let options = ServerOptions {
        idle_unload: idle,
        vram_margin_mb: 777,
        ready_timeout: Duration::from_secs(3),
    };
    let server = ModelServer::new(
        Role::Embeddings,
        AiDir::new(&root),
        move || Some((PathBuf::from(FAKE), m.clone())),
        options,
        move |e| ev.lock().unwrap().push(e),
    );
    Fixture {
        _tmp: tmp,
        root,
        model,
        server,
        events,
    }
}

fn states(f: &Fixture) -> Vec<ServerState> {
    f.events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            ServerEvent::State(_, s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

fn wait_for(what: &str, cond: impl Fn() -> bool) {
    let t = Instant::now();
    while !cond() {
        assert!(t.elapsed() < Duration::from_secs(10), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn key_files(root: &Path) -> usize {
    std::fs::read_dir(root.join("run")).map_or(0, |d| d.count())
}

#[test]
fn the_first_request_launches_and_later_ones_reuse_it() {
    let f = fixture("ok", None);
    assert!(!f.server.is_running(), "nothing before the first request");
    assert_eq!(f.server.state(), ServerState::Stopped);
    let v = f
        .server
        .embed(&["a".into(), "b".into(), "c".into()])
        .unwrap();
    assert_eq!(v, [vec![1.0, 0.0], vec![1.0, 1.0], vec![1.0, 2.0]]);
    let first = f.server.ensure().unwrap();
    f.server.embed(&["d".into()]).unwrap();
    assert_eq!(f.server.ensure().unwrap(), first, "same process");
    assert_eq!(states(&f), [ServerState::Loading, ServerState::Ready]);
    assert_eq!(f.server.state(), ServerState::Ready, "in memory");
    assert_eq!(key_files(&f.root), 1);

    // The command line it got: fit, no -ngl, key in a file.
    let args = std::fs::read_to_string(format!("{}.args", f.model.display())).unwrap();
    let args: Vec<&str> = args.lines().collect();
    let after = |flag: &str| args[args.iter().position(|a| *a == flag).unwrap() + 1];
    assert_eq!(after("--fit-target"), "777");
    assert_eq!(after("--host"), "127.0.0.1");
    assert!(!args.contains(&"-ngl") && !args.contains(&"--api-key"));
    assert!(
        !args.iter().any(|a| a.contains(&first.api_key)),
        "the key is not on the command line"
    );

    // Its output reaches the log, fit lines included.
    let logs: Vec<String> = f
        .events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|e| match e {
            ServerEvent::Log(_, l) => Some(l.clone()),
            _ => None,
        })
        .collect();
    assert!(logs.iter().any(|l| l.contains("offloaded 25/25 layers")));

    f.server.stop();
    wait_for("stopped", || {
        !f.server.is_running() && key_files(&f.root) == 0
    });
    wait_for("stopped event", || {
        states(&f).last() == Some(&ServerState::Stopped)
    });
    assert_eq!(f.server.state(), ServerState::Stopped);
    assert!(
        f.events
            .lock()
            .unwrap()
            .contains(&ServerEvent::Exited(Role::Embeddings))
    );
}

#[test]
fn an_idle_server_is_killed_and_relaunched_on_demand() {
    let f = fixture("ok", Some(Duration::from_millis(300)));
    let first = f.server.ensure().unwrap();
    // Requests keep it alive.
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(150));
        f.server.embed(&["x".into()]).unwrap();
    }
    assert!(f.server.is_running());
    wait_for("idle kill", || !f.server.is_running());
    let second = f.server.ensure().unwrap();
    assert_ne!(first.api_key, second.api_key, "a new key per launch");
}

#[test]
fn a_crash_is_reported_and_the_next_request_relaunches() {
    let f = fixture("crash_on_embed", None);
    f.server.ensure().unwrap();
    let err = f.server.embed(&["x".into()]).unwrap_err();
    assert!(matches!(err, RuntimeError::Exited(_)), "{err}");
    wait_for("crash noticed", || {
        matches!(states(&f).last(), Some(ServerState::Failed { .. }))
    });
    // Relaunched by the next request.
    std::fs::write(&f.model, "ok").unwrap();
    f.server.embed(&["x".into()]).unwrap();
    assert!(f.server.is_running());
}

#[test]
fn a_failed_launch_says_why() {
    let f = fixture("fail", None);
    let err = f.server.ensure().unwrap_err();
    assert!(
        matches!(&err, RuntimeError::Exited(why) if why.contains("failed to load model")),
        "{err}"
    );
    assert!(matches!(
        states(&f).last(),
        Some(ServerState::Failed { .. })
    ));
    wait_for("key file deleted", || key_files(&f.root) == 0);
}

#[test]
fn a_server_that_never_gets_ready_times_out() {
    let f = fixture("never_ready", None);
    let err = f.server.ensure().unwrap_err();
    assert_eq!(err, RuntimeError::Timeout(3));
    wait_for("killed", || !f.server.is_running());
}

#[test]
fn not_installed_launches_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let server = ModelServer::embeddings(AiDir::new(tmp.path()), ServerOptions::default(), |_| {});
    assert_eq!(server.ensure().unwrap_err(), RuntimeError::NotInstalled);
    assert!(!tmp.path().join("run").exists());
}

#[test]
fn stop_if_idle_stops_an_idle_server_and_the_next_request_relaunches_it() {
    let f = fixture("ok", None);
    assert!(!f.server.stop_if_idle(), "nothing to stop before a launch");
    let first = f.server.ensure().unwrap();
    assert!(f.server.stop_if_idle());
    wait_for("stopped", || {
        !f.server.is_running() && key_files(&f.root) == 0
    });
    assert_eq!(f.server.state(), ServerState::Stopped);
    let second = f.server.ensure().unwrap();
    assert_ne!(first.api_key, second.api_key);
}

#[test]
fn stop_if_idle_leaves_a_server_with_a_request_in_flight() {
    let f = fixture("ok", None);
    f.server.ensure().unwrap();
    let guard = f.server.request_guard();
    assert!(!f.server.stop_if_idle(), "an answer is being streamed");
    std::thread::sleep(Duration::from_millis(100));
    assert!(f.server.is_running());
    drop(guard);
    assert!(f.server.stop_if_idle(), "idle once the request is over");
    wait_for("stopped", || !f.server.is_running());
}

#[test]
fn each_role_applies_its_own_idle_delay() {
    // The LLM role gets the short delay, the embedding role keeps its own.
    let settings = fennec_ai::AiOptions {
        idle_unload_minutes: 0,
        llm_idle_unload_minutes: 1,
        ..fennec_ai::AiOptions::default()
    };
    let llm = ServerOptions::for_role(Role::Llm, &settings);
    let emb = ServerOptions::for_role(Role::Embeddings, &settings);
    assert_eq!(llm.idle_unload, Some(Duration::from_secs(60)));
    assert_eq!(emb.idle_unload, None);
    // Applied live: a server told "unload after 200 ms" goes, one told
    // "never" stays.
    let short = fixture("ok", None);
    short.server.ensure().unwrap();
    short.server.set_options(ServerOptions {
        idle_unload: Some(Duration::from_millis(200)),
        ..emb
    });
    let never = fixture("ok", Some(Duration::from_millis(200)));
    never.server.ensure().unwrap();
    never.server.set_options(ServerOptions {
        idle_unload: None,
        ..llm
    });
    wait_for("short delay kills", || !short.server.is_running());
    std::thread::sleep(Duration::from_millis(600));
    assert!(never.server.is_running());
}

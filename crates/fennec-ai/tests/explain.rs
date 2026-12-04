//! Explanations against a fake `llama-server` (no model, no GPU): the
//! launch flags of the LLM role, streaming, cancel, errors, the custom endpoint.

use fennec_ai::explain::{
    Backend, CancelToken, Context, CustomEndpoint, ExplainError, Explainer, Lang, Outcome,
    TargetKind,
};
use fennec_ai::{AiDir, ModelServer, Role, RuntimeError, ServerOptions};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FAKE: &str = env!("CARGO_BIN_EXE_fake-llama-server");

struct Fixture {
    _tmp: tempfile::TempDir,
    model: PathBuf,
    server: ModelServer,
}

fn fixture(mode: &str, idle: Option<Duration>) -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let model = tmp.path().join("llm.gguf");
    std::fs::write(&model, mode).unwrap();
    let m = model.clone();
    let server = ModelServer::new(
        Role::Llm,
        AiDir::new(tmp.path().join("ai")),
        move || Some((PathBuf::from(FAKE), m.clone())),
        ServerOptions {
            idle_unload: idle,
            vram_margin_mb: 1536,
            ready_timeout: Duration::from_secs(3),
        },
        |_| {},
    );
    Fixture {
        _tmp: tmp,
        model,
        server,
    }
}

fn context() -> Context {
    Context {
        kind: TargetKind::Symbol,
        title: "ASpawner::SpawnNPC".into(),
        text: "7: void ASpawner::SpawnNPC()".into(),
        truncated: false,
    }
}

fn wait_for(what: &str, cond: impl Fn() -> bool) {
    let t = Instant::now();
    while !cond() {
        assert!(t.elapsed() < Duration::from_secs(10), "timed out: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn chat_log(f: &Fixture) -> String {
    std::fs::read_to_string(format!("{}.chat", f.model.display())).unwrap_or_default()
}

fn collect(explainer: &Explainer, cancel: &CancelToken) -> (Result<Outcome, ExplainError>, String) {
    let mut text = String::new();
    let r = explainer.explain(&context(), Lang::Fr, cancel, &mut |t| text.push_str(t));
    (r, text)
}

#[test]
fn the_llm_is_launched_with_its_flags_and_streams_its_answer() {
    let f = fixture("ok", None);
    let explainer = Explainer::new(Backend::Local(f.server.clone()));
    assert!(!f.server.is_running(), "nothing before the first request");
    let (r, text) = collect(&explainer, &CancelToken::default());
    assert_eq!(r, Ok(Outcome::Finished));
    assert_eq!(text, "Hello world", "thinking is not part of the answer");
    assert!(f.server.is_running());

    // Launch flags of the role (ticket 09): no prompt cache, thinking off,
    // one slot; the fit stays the server's job.
    let args = std::fs::read_to_string(format!("{}.args", f.model.display())).unwrap();
    let args: Vec<&str> = args.lines().collect();
    let after = |flag: &str| args[args.iter().position(|a| *a == flag).unwrap() + 1];
    assert_eq!(after("--cache-ram"), "0");
    assert_eq!(after("--reasoning"), "off");
    assert_eq!(after("--parallel"), "1");
    assert_eq!(after("-c"), "10240");
    assert!(!args.contains(&"-ngl") && !args.contains(&"--embedding"));

    // The request: the prompts in the UI language, streamed, with the key.
    let body: serde_json::Value =
        serde_json::from_slice(&std::fs::read(format!("{}.chatbody", f.model.display())).unwrap())
            .unwrap();
    assert_eq!(body["stream"], true);
    assert_eq!(body["messages"][0]["role"], "system");
    assert!(
        body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("Réponds en français")
    );
    assert!(
        body["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("ASpawner::SpawnNPC")
    );
    assert!(
        body.get("model").is_none(),
        "the pinned server has one model"
    );
    assert!(chat_log(&f).contains("auth=yes"));
}

#[test]
fn a_cancel_stops_the_stream_at_once_and_the_server_sees_the_client_leave() {
    // A stream is a request in flight: the idle unload (300 ms) waits.
    let f = fixture("slow_chat", Some(Duration::from_millis(300)));
    let explainer = Arc::new(Explainer::new(Backend::Local(f.server.clone())));
    let cancel = CancelToken::default();
    let tokens = Arc::new(Mutex::new(0usize));
    let (e, c, t) = (explainer.clone(), cancel.clone(), tokens.clone());
    let worker = std::thread::spawn(move || {
        e.explain(&context(), Lang::En, &c, &mut |_| *t.lock().unwrap() += 1)
    });
    wait_for("first tokens", || *tokens.lock().unwrap() >= 3);
    std::thread::sleep(Duration::from_millis(500));
    assert!(f.server.is_running(), "not unloaded during an answer");

    let asked = Instant::now();
    cancel.cancel();
    let result = worker.join().unwrap();
    assert_eq!(result, Ok(Outcome::Cancelled));
    assert!(asked.elapsed() < Duration::from_millis(500), "at once");
    let at_cancel = *tokens.lock().unwrap();
    wait_for("the server sees the client leave", || {
        chat_log(&f).contains("closed")
    });
    assert_eq!(
        *tokens.lock().unwrap(),
        at_cancel,
        "nothing after the cancel"
    );
    // The stream is over: the server goes idle and is unloaded.
    wait_for("idle unload after the answer", || !f.server.is_running());
}

#[test]
fn a_cancel_before_the_start_launches_nothing() {
    let f = fixture("ok", None);
    let explainer = Explainer::new(Backend::Local(f.server.clone()));
    let cancel = CancelToken::default();
    cancel.cancel();
    let (r, text) = collect(&explainer, &cancel);
    assert_eq!(r, Ok(Outcome::Cancelled));
    assert!(text.is_empty());
    assert!(!f.server.is_running());
}

#[test]
fn a_server_error_is_reported_with_its_reason() {
    let f = fixture("chat_error", None);
    let explainer = Explainer::new(Backend::Local(f.server.clone()));
    let (r, text) = collect(&explainer, &CancelToken::default());
    let Err(ExplainError::Chat(e)) = r else {
        panic!("{r:?}")
    };
    assert!(e.contains("500") && e.contains("model not found"), "{e}");
    assert!(text.is_empty());
}

#[test]
fn a_model_that_is_not_downloaded_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let server = ModelServer::new(
        Role::Llm,
        AiDir::new(tmp.path().join("ai")),
        || None,
        ServerOptions::default(),
        |_| {},
    );
    let explainer = Explainer::new(Backend::Local(server));
    let (r, _) = collect(&explainer, &CancelToken::default());
    assert_eq!(r, Err(ExplainError::Runtime(RuntimeError::NotInstalled)));
}

#[test]
fn a_custom_endpoint_gets_the_model_name_and_no_key_and_launches_nothing() {
    // The fake stands in for Ollama: reached through its address, with the
    // endpoint setting (the server below is only a stand-in to listen).
    let f = fixture("ok", None);
    let listening = f.server.ensure().unwrap();
    let custom = CustomEndpoint::parse(&listening.base_url, " qwen3:4b ").unwrap();
    assert_eq!(custom.base_url, format!("{}/v1", listening.base_url));
    let before = chat_log(&f);
    let explainer = Explainer::new(Backend::Custom(custom));
    let (r, text) = collect(&explainer, &CancelToken::default());
    assert_eq!(r, Ok(Outcome::Finished));
    assert_eq!(text, "Hello world");
    let body: serde_json::Value =
        serde_json::from_slice(&std::fs::read(format!("{}.chatbody", f.model.display())).unwrap())
            .unwrap();
    assert_eq!(body["model"], "qwen3:4b");
    assert_eq!(
        chat_log(&f).strip_prefix(&before).unwrap().trim(),
        "auth=no"
    );
}

#[test]
fn an_unreachable_custom_endpoint_is_an_error_not_a_hang() {
    let custom = CustomEndpoint::parse("http://127.0.0.1:1", "").unwrap();
    let explainer = Explainer::new(Backend::Custom(custom));
    let t = Instant::now();
    let (r, _) = collect(&explainer, &CancelToken::default());
    assert!(matches!(r, Err(ExplainError::Chat(_))), "{r:?}");
    assert!(t.elapsed() < Duration::from_secs(8));
}

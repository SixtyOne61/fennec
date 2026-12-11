//! The debug host started as Fennec starts it ([`Adapter`]: `fennec-runner`,
//! its job, the DAP [`Client`]), debugging the `fennec-debuggee` fixture.

#![cfg(windows)]

use fennec_debug::adapter::{Adapter, host_command};
use fennec_debug::client::Incoming;
use fennec_debug::session::HostEvent;
use serde_json::json;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

const HOST: &str = env!("CARGO_BIN_EXE_fennec-debug-host");
const DEBUGGEE: &str = env!("CARGO_BIN_EXE_fennec-debuggee");
const TIMEOUT: Duration = Duration::from_secs(90);

/// The host's exit code and whether it was killed.
type Exit = (Option<i32>, bool);

/// The test host is its own executable: no `debug-host` argument.
fn start() -> (Adapter, Receiver<Incoming>, Receiver<Exit>) {
    let mut spec = host_command(Path::new(HOST));
    spec.args.clear();
    let (tx, messages) = mpsc::channel();
    let (exit_tx, exits) = mpsc::channel();
    let adapter = Adapter::start(
        &spec,
        move |m| {
            let _ = tx.send(m);
        },
        move |code, killed| {
            let _ = exit_tx.send((code, killed));
        },
    )
    .expect("start the host");
    (adapter, messages, exits)
}

/// The next event `name` (others skipped).
fn event(messages: &Receiver<Incoming>, name: &str) -> HostEvent {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match messages.recv_timeout(left).expect("event in time") {
            Incoming::Event { event, body } if event == name => {
                return HostEvent::parse(&event, &body);
            }
            Incoming::Closed(why) => panic!("closed before `{name}`: {why}"),
            Incoming::Event { .. } => {}
        }
    }
}

fn process_ended(pid: u32, within: Duration) -> bool {
    // SAFETY: a handle opened, waited on and closed here.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            return true;
        };
        let ended = WaitForSingleObject(handle, within.as_millis() as u32) == WAIT_OBJECT_0;
        let _ = CloseHandle(handle);
        ended
    }
}

#[test]
fn a_session_through_the_client_then_the_host_killed_takes_the_launched_process() {
    let (adapter, messages, exits) = start();
    let client = &adapter.client;
    let caps = client
        .call(
            "initialize",
            json!({"adapterID": "fennec", "linesStartAt1": true}),
        )
        .unwrap();
    assert_eq!(caps["supportsConfigurationDoneRequest"], true);
    client
        .call("launch", json!({"program": DEBUGGEE, "args": ["loop"]}))
        .unwrap();
    let HostEvent::Process { pid } = event(&messages, "process") else {
        panic!("no process event")
    };
    client.call("configurationDone", json!({})).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!process_ended(pid, Duration::ZERO), "the debuggee runs");

    // The host dies (crash, Task Manager): its job takes the debuggee.
    adapter.process.kill();
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if let Incoming::Closed(_) = messages.recv_timeout(left).expect("closed in time") {
            break;
        }
    }
    let (_, killed) = exits.recv_timeout(TIMEOUT).unwrap();
    assert!(killed);
    assert!(client.call("threads", json!({})).is_err());
    assert!(
        process_ended(pid, Duration::from_secs(10)),
        "the debuggee was killed"
    );
}

#[test]
fn closing_the_input_ends_the_host_and_its_launched_process() {
    let (adapter, messages, exits) = start();
    let client = &adapter.client;
    client.call("initialize", json!({})).unwrap();
    client
        .call("launch", json!({"program": DEBUGGEE, "args": ["loop"]}))
        .unwrap();
    let HostEvent::Process { pid } = event(&messages, "process") else {
        panic!("no process event")
    };
    client.call("configurationDone", json!({})).unwrap();
    // What Fennec does when a `disconnect` gets no answer.
    client.close_input();
    let (code, killed) = exits.recv_timeout(TIMEOUT).unwrap();
    assert_eq!((code, killed), (Some(0), false));
    assert!(process_ended(pid, Duration::from_secs(10)));
}

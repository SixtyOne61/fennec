//! The debug host driven over DAP, as Fennec drives it: the host executable
//! (`fennec-debug-host`, what `fennec.exe debug-host` runs) debugging the
//! `fennec-debuggee` fixture (`tests/fixtures/debuggee/main.rs`).

#![cfg(windows)]

use fennec_debug::dap;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::BufReader;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

const TIMEOUT: Duration = Duration::from_secs(90);

const HOST: &str = env!("CARGO_BIN_EXE_fennec-debug-host");
const DEBUGGEE: &str = env!("CARGO_BIN_EXE_fennec-debuggee");
const SOURCE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/debuggee/main.rs"
);

/// The line holding `// MARK: <name>`.
fn mark(name: &str) -> u64 {
    line_where(|l| l.trim_end().ends_with(&format!("// MARK: {name}")))
}

/// The first line of the fixture that `matches`.
fn line_where(matches: impl Fn(&str) -> bool) -> u64 {
    let text = std::fs::read_to_string(SOURCE).unwrap();
    let index = text
        .lines()
        .position(matches)
        .expect("no such line in the fixture");
    index as u64 + 1
}

/// The source path as a client may write it: other case, `/` and `\`
/// mixed (the manifest dir has `\`, the rest `/`).
fn source_path() -> String {
    SOURCE.to_uppercase()
}

struct Client {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
    seq: i64,
    events: VecDeque<Value>,
}

impl Client {
    fn start() -> Client {
        let mut child = Command::new(HOST)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start the host");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut input = BufReader::new(stdout);
            while let Ok(Some(message)) = dap::read_message(&mut input) {
                if tx.send(message).is_err() {
                    return;
                }
            }
        });
        let mut client = Client {
            child,
            stdin,
            rx,
            seq: 0,
            events: VecDeque::new(),
        };
        let caps = client.ok(
            "initialize",
            json!({"adapterID": "fennec", "linesStartAt1": true}),
        );
        assert_eq!(caps["supportsConfigurationDoneRequest"], true);
        client
    }

    fn next(&mut self, deadline: Instant) -> Value {
        let left = deadline.saturating_duration_since(Instant::now());
        self.rx
            .recv_timeout(left)
            .unwrap_or_else(|_| panic!("no message in time; events: {:#?}", self.events))
    }

    fn request(&mut self, command: &str, arguments: Value) -> Value {
        self.seq += 1;
        let seq = self.seq;
        dap::write_message(
            &mut self.stdin,
            &json!({"seq": seq, "type": "request", "command": command, "arguments": arguments}),
        )
        .unwrap();
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let message = self.next(deadline);
            if message["type"] == "response" && message["request_seq"] == seq {
                assert_eq!(message["command"], command);
                return message;
            }
            if message["type"] == "event" {
                self.events.push_back(message);
            }
        }
    }

    /// The body of a successful response.
    fn ok(&mut self, command: &str, arguments: Value) -> Value {
        let response = self.request(command, arguments);
        assert_eq!(response["success"], true, "{command}: {response}");
        response.get("body").cloned().unwrap_or(Value::Null)
    }

    /// The body of the next `name` event.
    fn event(&mut self, name: &str) -> Value {
        if let Some(i) = self.events.iter().position(|e| e["event"] == name) {
            let event = self.events.remove(i).unwrap();
            return event.get("body").cloned().unwrap_or(Value::Null);
        }
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let message = self.next(deadline);
            if message["type"] == "event" {
                if message["event"] == name {
                    return message.get("body").cloned().unwrap_or(Value::Null);
                }
                self.events.push_back(message);
            }
        }
    }

    fn stopped(&mut self) -> Value {
        let stopped = self.event("stopped");
        assert!(stopped["threadId"].as_u64().is_some(), "{stopped}");
        stopped
    }

    fn launch(&mut self, mode: &str) -> u32 {
        self.launch_with(mode, json!({}))
    }

    /// `launch` with more arguments (`stopOnEnsure`...).
    fn launch_with(&mut self, mode: &str, extra: Value) -> u32 {
        let mut args =
            json!({"program": DEBUGGEE, "args": [mode], "env": {"FENNEC_DEBUGGEE_EXIT": "7"}});
        for (k, v) in extra.as_object().unwrap() {
            args[k] = v.clone();
        }
        self.ok("launch", args);
        self.event("initialized");
        self.event("process")["systemProcessId"].as_u64().unwrap() as u32
    }

    fn top_frames(&mut self, thread: &Value) -> Vec<Value> {
        let trace = self.ok("stackTrace", json!({"threadId": thread, "levels": 20}));
        trace["stackFrames"].as_array().unwrap().clone()
    }

    /// The variables of the top frame of `thread`, by name.
    fn locals(&mut self, thread: &Value) -> Vec<Value> {
        let frames = self.top_frames(thread);
        let scopes = self.ok("scopes", json!({"frameId": frames[0]["id"]}));
        let reference = scopes["scopes"][0]["variablesReference"].clone();
        let variables = self.ok("variables", json!({"variablesReference": reference}));
        variables["variables"].as_array().unwrap().clone()
    }

    fn wait_exit(&mut self) {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            if self.child.try_wait().unwrap().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the host did not exit");
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn find<'a>(variables: &'a [Value], name: &str) -> &'a Value {
    variables
        .iter()
        .find(|v| v["name"] == name)
        .unwrap_or_else(|| panic!("no variable {name} in {variables:#?}"))
}

/// The number in a DbgEng value text (`42`, `0n42`).
fn number(value: &Value) -> i64 {
    let text = value["value"].as_str().unwrap().trim();
    let text = text.strip_prefix("0n").unwrap_or(text);
    text.parse()
        .unwrap_or_else(|_| panic!("not a number: {value}"))
}

/// Whether `pid` has ended within `timeout`.
fn process_ends(pid: u32, timeout: Duration) -> bool {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            return true; // already gone
        };
        let result = WaitForSingleObject(handle, timeout.as_millis() as u32);
        let _ = CloseHandle(handle);
        result == WAIT_OBJECT_0
    }
}

#[test]
fn breakpoint_stack_steps_and_variables() {
    let mut client = Client::start();
    // Set before the process exists: unverified, bound once it is loaded.
    let set = client.ok(
        "setBreakpoints",
        json!({"source": {"path": source_path()}, "breakpoints": [{"line": mark("compute_count")}]}),
    );
    let bp = &set["breakpoints"][0];
    assert_eq!(bp["verified"], false);
    let bp_id = bp["id"].clone();
    client.launch("run");
    let changed = client.event("breakpoint");
    assert_eq!(changed["reason"], "changed");
    assert_eq!(changed["breakpoint"]["id"], bp_id);
    assert_eq!(changed["breakpoint"]["verified"], true);
    assert_eq!(changed["breakpoint"]["line"], mark("compute_count"));

    // Anything unsupported is an error, never a crash.
    let response = client.request("evaluate", json!({"expression": "1+1"}));
    assert_eq!(response["success"], false);

    client.ok("configurationDone", json!({}));
    let stopped = client.stopped();
    assert_eq!(stopped["reason"], "breakpoint");
    assert_eq!(stopped["hitBreakpointIds"], json!([bp_id]));
    let thread = stopped["threadId"].clone();
    let threads = client.ok("threads", json!({}));
    assert!(
        threads["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == thread)
    );

    let frames = client.top_frames(&thread);
    let name = |f: &Value| f["name"].as_str().unwrap().to_string();
    assert!(name(&frames[0]).contains("compute"), "{frames:#?}");
    assert_eq!(frames[0]["line"], mark("compute_count"));
    assert!(
        frames[0]["source"]["path"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .replace('/', "\\")
            .ends_with(r"debuggee\main.rs"),
        "{frames:#?}"
    );
    assert!(name(&frames[1]).contains("main"), "{frames:#?}");
    assert_eq!(frames[1]["line"], mark("main_call"));
    // Each frame names its module's image.
    assert_eq!(frames[0]["moduleId"], "fennec_debuggee.exe", "{frames:#?}");
    // The call stack is read by pages.
    let page = client.ok(
        "stackTrace",
        json!({"threadId": thread, "startFrame": 1, "levels": 1}),
    );
    let page_frames = page["stackFrames"].as_array().unwrap();
    assert_eq!(page_frames.len(), 1);
    assert_eq!(page_frames[0]["name"], frames[1]["name"]);
    assert!(page["totalFrames"].as_u64().unwrap() >= frames.len() as u64);

    // Step over: the next line; the struct parameter and its field.
    client.ok("next", json!({"threadId": thread}));
    let stopped = client.stopped();
    assert_eq!(stopped["reason"], "step");
    let frames = client.top_frames(&thread);
    assert_eq!(frames[0]["line"], mark("compute_call"));
    let locals = client.locals(&thread);
    assert_eq!(number(find(&locals, "count")), 40);
    // Not assigned yet: no location holds it, shown as such.
    assert_eq!(find(&locals, "total")["value"], "<optimized away>");
    let p = find(&locals, "p");
    let reference = p["variablesReference"].as_u64().unwrap();
    assert!(reference > 0, "{p}");
    let fields = client.ok("variables", json!({"variablesReference": reference}));
    let fields = fields["variables"].as_array().unwrap();
    assert_eq!(number(find(fields, "x")), 2);
    assert_eq!(number(find(fields, "y")), 3);

    // Step into `add`.
    client.ok("stepIn", json!({"threadId": thread}));
    assert_eq!(client.stopped()["reason"], "step");
    let frames = client.top_frames(&thread);
    assert!(name(&frames[0]).contains("add"), "{frames:#?}");
    let line = frames[0]["line"].as_u64().unwrap();
    assert!(
        (line_where(|l| l.starts_with("fn add("))..=mark("add_sum")).contains(&line),
        "landed on {line}"
    );

    // Step out: back on the call line of `compute`.
    client.ok("stepOut", json!({"threadId": thread}));
    assert_eq!(client.stopped()["reason"], "step");
    let frames = client.top_frames(&thread);
    assert!(name(&frames[0]).contains("compute"), "{frames:#?}");
    assert_eq!(frames[0]["line"], mark("compute_call"));

    client.ok("next", json!({"threadId": thread}));
    client.stopped();
    let frames = client.top_frames(&thread);
    assert_eq!(frames[0]["line"], mark("compute_after"));

    client.ok("continue", json!({"threadId": thread}));
    assert_eq!(client.event("exited")["exitCode"], 7);
    client.event("terminated");
    client.ok("disconnect", json!({}));
    client.wait_exit();
}

/// `source.adapterData.modules` for the fixture: its image's stem, or a
/// stem no module has.
fn scoped_breakpoint(stem: &str) -> Value {
    json!({"source": {"path": source_path(), "adapterData": {"modules": [stem]}},
           "breakpoints": [{"line": mark("compute_count")}]})
}

#[test]
fn a_breakpoint_with_the_stem_of_its_module_binds_there() {
    let stem = std::path::Path::new(DEBUGGEE)
        .file_stem()
        .unwrap()
        .to_string_lossy()
        .to_uppercase();
    let mut client = Client::start();
    // The exact line, and a blank line before `compute`: bound to the next
    // line that has code, never an earlier one.
    let blank = mark("compute_count") - 3;
    let mut asked = scoped_breakpoint(&stem);
    asked["breakpoints"] = json!([{"line": mark("compute_count")}, {"line": blank}]);
    client.ok("setBreakpoints", asked);
    client.launch("run");
    let mut lines = Vec::new();
    for _ in 0..2 {
        let changed = client.event("breakpoint");
        assert_eq!(changed["breakpoint"]["verified"], true, "{changed}");
        lines.push(changed["breakpoint"]["line"].as_u64().unwrap());
    }
    lines.sort();
    assert!(
        lines[0] > blank && lines[0] <= mark("compute_count"),
        "{lines:?}"
    );
    assert_eq!(lines[1], mark("compute_count"));
    client.ok("configurationDone", json!({}));
    assert_eq!(client.stopped()["reason"], "breakpoint");
    client.ok("disconnect", json!({}));
    client.wait_exit();
}

#[test]
fn a_breakpoint_whose_stems_match_no_module_stays_unbound() {
    let mut client = Client::start();
    let set = client.ok("setBreakpoints", scoped_breakpoint("UnrealEditor-Nothing"));
    assert_eq!(set["breakpoints"][0]["verified"], false);
    client.launch("run");
    client.ok("configurationDone", json!({}));
    // The program runs to its end: never bound, never hit.
    client.event("exited");
    assert!(
        !client
            .events
            .iter()
            .any(|e| e["event"] == "breakpoint" || e["event"] == "stopped"),
        "{:#?}",
        client.events
    );
    client.ok("disconnect", json!({}));
    client.wait_exit();
}

/// A client stopped by a breakpoint at the slow line, and its thread.
fn at_the_slow_line() -> (Client, Value) {
    let mut client = Client::start();
    client.launch("slow");
    client.ok(
        "setBreakpoints",
        json!({"source": {"path": source_path()}, "breakpoints": [{"line": mark("slow_line")}]}),
    );
    client.ok("configurationDone", json!({}));
    let stopped = client.stopped();
    assert_eq!(stopped["reason"], "breakpoint");
    let thread = stopped["threadId"].clone();
    (client, thread)
}

/// A client stepping over the slow line, and the thread that steps.
fn stepping_over_the_slow_line() -> (Client, Value) {
    let (mut client, thread) = at_the_slow_line();
    client.ok("next", json!({"threadId": thread}));
    (client, thread)
}

#[test]
fn a_step_over_a_slow_line_ends_on_the_next_one() {
    let (mut client, thread) = stepping_over_the_slow_line();
    // Wakes the host's wait, in its first slice then in a later one: the
    // step goes on.
    for _ in 0..2 {
        std::thread::sleep(Duration::from_millis(50));
        client.ok("threads", json!({}));
        std::thread::sleep(Duration::from_millis(250));
    }
    let stopped = client.stopped();
    assert_eq!(stopped["reason"], "step");
    assert_eq!(stopped["threadId"], thread);
    let frames = client.top_frames(&thread);
    assert_eq!(frames[0]["line"], mark("slow_after"), "{frames:#?}");
    client.ok("continue", json!({"threadId": thread}));
    assert_eq!(client.event("exited")["exitCode"], 7);
}

#[test]
fn a_breakpoint_set_during_a_step_pauses_instead_of_losing_the_step() {
    let (mut client, thread) = stepping_over_the_slow_line();
    std::thread::sleep(Duration::from_millis(300));
    let set = client.ok(
        "setBreakpoints",
        json!({"source": {"path": source_path()}, "breakpoints": [{"line": mark("slow_after")}]}),
    );
    assert_eq!(set["breakpoints"][0]["verified"], true);
    let stopped = client.stopped();
    assert_eq!(stopped["reason"], "pause");
    // The thread that was stepping, not the break-in's.
    assert_eq!(stopped["threadId"], thread);
    client.ok("continue", json!({"threadId": thread}));
    assert_eq!(client.stopped()["reason"], "breakpoint");
    client.ok("continue", json!({"threadId": thread}));
    assert_eq!(client.event("exited")["exitCode"], 7);
}

#[test]
fn a_disconnect_during_a_step_ends_without_a_stop() {
    let (mut client, _) = stepping_over_the_slow_line();
    std::thread::sleep(Duration::from_millis(300));
    client.ok("disconnect", json!({}));
    assert!(client.events.iter().all(|e| e["event"] != "stopped"));
    client.wait_exit();
}

#[test]
fn pause_while_looping_then_disconnect_kills_the_launched_process() {
    let mut client = Client::start();
    let pid = client.launch("loop");
    client.ok("configurationDone", json!({}));
    std::thread::sleep(Duration::from_millis(300));
    client.ok("pause", json!({"threadId": 0}));
    let stopped = client.stopped();
    assert_eq!(stopped["reason"], "pause");
    let frames = client.top_frames(&stopped["threadId"].clone());
    assert!(
        frames
            .iter()
            .any(|f| f["name"].as_str().unwrap().contains("spin")),
        "{frames:#?}"
    );
    client.ok("continue", json!({}));
    std::thread::sleep(Duration::from_millis(100));
    // Sent while it runs: answered after a break-in.
    client.ok("disconnect", json!({}));
    client.wait_exit();
    assert!(process_ends(pid, Duration::from_secs(10)));
}

#[test]
fn a_second_chance_access_violation_stops_as_an_exception() {
    let mut client = Client::start();
    let pid = client.launch("crash");
    client.ok("configurationDone", json!({}));
    let stopped = client.stopped();
    assert_eq!(stopped["reason"], "exception");
    assert!(
        stopped["description"]
            .as_str()
            .unwrap()
            .contains("Access violation"),
        "{stopped}"
    );
    assert!(
        stopped["text"].as_str().unwrap().contains("0xC0000005"),
        "{stopped}"
    );
    let frames = client.top_frames(&stopped["threadId"].clone());
    assert!(
        frames[0]["name"].as_str().unwrap().contains("crash"),
        "{frames:#?}"
    );
    assert_eq!(frames[0]["line"], mark("crash_write"));
    client.ok("terminate", json!({}));
    client.event("terminated");
    assert!(process_ends(pid, Duration::from_secs(10)));
    client.ok("disconnect", json!({}));
    client.wait_exit();
}

#[test]
fn a_debug_break_stops_and_continues_past_it() {
    let mut client = Client::start();
    // Not an ensure (no lambda of its own): it stops even with the ensures
    // skipped, as a `check` must.
    client.launch_with("break", json!({"stopOnEnsure": false}));
    client.ok("configurationDone", json!({}));
    let stopped = client.stopped();
    assert_eq!(stopped["reason"], "exception");
    assert_eq!(stopped["description"], "Debug break");
    let output = client.event("output");
    assert_eq!(output["category"], "stdout");
    assert!(
        output["output"]
            .as_str()
            .unwrap()
            .contains("hello from the debuggee"),
        "{output}"
    );
    let frames = client.top_frames(&stopped["threadId"].clone());
    assert!(
        frames[0]["name"].as_str().unwrap().contains("debug_break"),
        "{frames:#?}"
    );
    // Like an ensure: the program goes on after it.
    client.ok("continue", json!({}));
    assert_eq!(client.event("exited")["exitCode"], 7);
    client.ok("disconnect", json!({}));
    client.wait_exit();
}

#[test]
fn ensures_go_on_and_a_check_stops_when_ensures_are_skipped() {
    let mut client = Client::start();
    client.launch_with("asserts", json!({"stopOnEnsure": false}));
    client.ok("configurationDone", json!({}));
    for expected in [
        "check",
        "passed_ensure_then_break",
        "passed_ensure_then_virtual_call",
    ] {
        let stopped = client.stopped();
        let frames = client.top_frames(&stopped["threadId"].clone());
        assert!(
            frames[0]["name"].as_str().unwrap().contains(expected),
            "{expected}: {frames:#?}"
        );
        client.ok("continue", json!({}));
    }
    for _ in 0..2 {
        let output = client.event("output");
        assert!(
            output["output"].as_str().unwrap().contains("Ensure failed"),
            "{output}"
        );
    }
    assert_eq!(client.event("exited")["exitCode"], 7);
    client.ok("disconnect", json!({}));
    client.wait_exit();
}

#[test]
fn an_ensure_stops_by_default() {
    let mut client = Client::start();
    client.launch_with("asserts", json!({}));
    client.ok("configurationDone", json!({}));
    let stopped = client.stopped();
    assert_eq!(stopped["description"], "Debug break");
    let frames = client.top_frames(&stopped["threadId"].clone());
    assert!(
        frames[0]["name"].as_str().unwrap().contains("ensure"),
        "{frames:#?}"
    );
    client.ok("terminate", json!({}));
    client.event("terminated");
    client.ok("disconnect", json!({}));
    client.wait_exit();
}

#[test]
fn an_attached_process_survives_disconnect_and_a_killed_host() {
    let mut debuggee = Command::new(DEBUGGEE)
        .arg("loop")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = debuggee.id();
    std::thread::sleep(Duration::from_millis(200));

    // Attach, hit a breakpoint, go on, disconnect while it runs.
    let mut client = Client::start();
    client.ok("attach", json!({"processId": pid}));
    client.event("initialized");
    let set = client.ok(
        "setBreakpoints",
        json!({"source": {"path": SOURCE}, "lines": [mark("tick_body")]}),
    );
    assert_eq!(set["breakpoints"][0]["verified"], true, "{set}");
    client.ok("configurationDone", json!({}));
    let stopped = client.stopped();
    assert_eq!(stopped["reason"], "breakpoint");
    client.ok("continue", json!({}));
    // The breakpoint is still there: removed with the detach.
    client.ok("disconnect", json!({}));
    client.wait_exit();
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        debuggee.try_wait().unwrap().is_none(),
        "killed by disconnect"
    );

    // Attach again, then kill the host: the process is detached.
    let mut client = Client::start();
    client.ok("attach", json!({"processId": pid}));
    client.event("initialized");
    client.ok("configurationDone", json!({}));
    std::thread::sleep(Duration::from_millis(200));
    client.child.kill().unwrap();
    client.wait_exit();
    std::thread::sleep(Duration::from_millis(1000));
    assert!(
        debuggee.try_wait().unwrap().is_none(),
        "killed with the host"
    );
    debuggee.kill().unwrap();
    let _ = debuggee.wait();
}

#[test]
fn an_attached_process_survives_terminate() {
    let mut debuggee = Command::new(DEBUGGEE)
        .arg("loop")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = debuggee.id();
    std::thread::sleep(Duration::from_millis(200));
    // `terminate`, and `disconnect` asking to terminate: both only detach.
    for (command, arguments) in [
        ("terminate", json!({})),
        ("disconnect", json!({"terminateDebuggee": true})),
    ] {
        let mut client = Client::start();
        client.ok("attach", json!({"processId": pid}));
        client.event("initialized");
        client.ok("configurationDone", json!({}));
        client.ok(command, arguments);
        if command == "terminate" {
            client.ok("disconnect", json!({}));
        }
        client.wait_exit();
        std::thread::sleep(Duration::from_millis(500));
        assert!(
            debuggee.try_wait().unwrap().is_none(),
            "killed by {command}"
        );
    }
    debuggee.kill().unwrap();
    let _ = debuggee.wait();
}

/// Gives `child` a DACL that lets everyone only wait for it and read its
/// name, as for a process of another user or an elevated one seen from a
/// normal one.
fn deny_debugging(child: &Child) {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1, SE_KERNEL_OBJECT,
        SetSecurityInfo,
    };
    use windows::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, PSECURITY_DESCRIPTOR,
    };
    use windows::core::w;
    unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION for everyone.
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:(A;;0x101000;;;WD)"),
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
        .unwrap();
        let mut present = false.into();
        let mut defaulted = false.into();
        let mut dacl: *mut ACL = std::ptr::null_mut();
        GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted).unwrap();
        SetSecurityInfo(
            HANDLE(child.as_raw_handle()),
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(dacl),
            None,
        )
        .ok()
        .unwrap();
        let _ = LocalFree(Some(HLOCAL(sd.0)));
    }
}

#[test]
fn attaching_without_the_rights_answers_access_denied() {
    let mut debuggee = Command::new(DEBUGGEE)
        .arg("loop")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    deny_debugging(&debuggee);
    let mut client = Client::start();
    let response = client.request("attach", json!({"processId": debuggee.id()}));
    let elevated = is_elevated();
    if !elevated {
        assert_eq!(response["success"], false, "{response}");
        let message = response["message"].as_str().unwrap();
        assert_eq!(
            fennec_debug::attach::AttachError::from_message(message),
            fennec_debug::attach::AttachError::AccessDenied,
            "{message}"
        );
    }
    client.ok("disconnect", json!({"terminateDebuggee": false}));
    client.wait_exit();
    // Never killed by a failed attach.
    assert!(debuggee.try_wait().unwrap().is_none());
    debuggee.kill().unwrap();
    let _ = debuggee.wait();
}

/// An elevated test run holds the debug privilege, which DbgEng enables:
/// the DACL does not stop it.
fn is_elevated() -> bool {
    use windows::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = windows::Win32::Foundation::HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).unwrap();
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        ok.is_ok() && elevation.TokenIsElevated != 0
    }
}

#[test]
fn locals_go_through_natvis_by_pages() {
    let natvis =
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/point.natvis").replace('/', "\\");
    let mut client = Client::start();
    client.ok(
        "setBreakpoints",
        json!({"source": {"path": source_path()}, "breakpoints": [{"line": mark("inspect_values")}]}),
    );
    client.launch_with(
        "inspect",
        json!({"natvis": [natvis, r"C:\no\such\file.natvis"]}),
    );
    // A natvis file that cannot be loaded is told, the session goes on.
    let output = client.event("output");
    assert_eq!(output["category"], "important", "{output}");
    assert!(output["output"].as_str().unwrap().contains("file.natvis"));
    client.ok("configurationDone", json!({}));
    let stopped = client.stopped();
    let thread = stopped["threadId"].clone();
    let locals = client.locals(&thread);
    let children = |client: &mut Client, v: &Value, start: u64, count: u64| {
        let reference = v["variablesReference"].as_u64().unwrap();
        assert!(reference > 0, "{v}");
        client.ok(
            "variables",
            json!({"variablesReference": reference, "start": start, "count": count}),
        )
    };

    // Rust's natvis (in the PDB): a string shows its text, a vector its length.
    assert_eq!(find(&locals, "name")["value"], "\"fennec\"");
    let items = find(&locals, "items").clone();
    assert_eq!(items["value"], "{ len=250 }");

    // A long value is cut.
    let long = find(&locals, "long")["value"].as_str().unwrap().to_string();
    assert_eq!(long.chars().count(), 1001, "{long}");
    assert!(long.starts_with("\"xxx") && long.ends_with('…'));

    // The test natvis: display string, items, and the fields in [Raw View].
    let p = find(&locals, "p").clone();
    assert_eq!(p["value"], "(2, 3)");
    let page = children(&mut client, &p, 0, 100);
    let fields = page["variables"].as_array().unwrap();
    let names: Vec<&str> = fields.iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["[sum]", "x", "[Raw View]"], "{fields:#?}");
    assert_eq!(number(find(fields, "[sum]")), 5);
    let raw = children(&mut client, find(fields, "[Raw View]"), 0, 100);
    let raw = raw["variables"].as_array().unwrap();
    assert_eq!(number(find(raw, "x")), 2);
    assert_eq!(number(find(raw, "y")), 3);

    // A pointer shows its address and the pointee's display, and expands
    // to the pointee.
    let origin = find(&locals, "origin").clone();
    let value = origin["value"].as_str().unwrap();
    assert!(
        value.starts_with("0x") && value.ends_with("{(2, 3)}"),
        "{value}"
    );
    let pointee = children(&mut client, &origin, 0, 100);
    assert_eq!(
        number(find(pointee["variables"].as_array().unwrap(), "[sum]")),
        5
    );

    // Items named by their natvis (a `TMap`'s keys), the free slot left out.
    let slots = children(&mut client, find(&locals, "slots"), 0, 100);
    let slots = slots["variables"].as_array().unwrap();
    let shown: Vec<(&str, i64)> = slots
        .iter()
        .filter(|v| v["name"] != "[Raw View]")
        .map(|v| (v["name"].as_str().unwrap(), number(v)))
        .collect();
    assert_eq!(
        shown,
        [("[slot 10]", 10), ("[slot 12]", 12), ("[slot 13]", 13)]
    );

    // Memory that cannot be read is shown as such, never as an error.
    let dangling = find(&locals, "dangling").clone();
    let value = dangling["value"].as_str().unwrap();
    assert!(value.starts_with("0x10 "), "{value}");
    assert!(value.ends_with("<unreadable memory>"), "{value}");
    let fields = children(&mut client, &dangling, 0, 100);
    let fields = fields["variables"].as_array().unwrap();
    assert_eq!(find(fields, "x")["value"], "<unreadable memory>");

    // Children by pages of 100: [len], [capacity], [Raw View], then items.
    let first = children(&mut client, &items, 0, 100);
    let list = first["variables"].as_array().unwrap();
    assert_eq!(list.len(), 100);
    assert_eq!(first["more"], true);
    assert_eq!(number(find(list, "[len]")), 250);
    assert_eq!(list[3]["name"], "[0]");
    assert_eq!(list[99]["name"], "[96]");
    let second = children(&mut client, &items, 100, 100);
    let list = second["variables"].as_array().unwrap();
    assert_eq!(list.len(), 100);
    assert_eq!(list[0]["name"], "[97]");
    assert_eq!(number(&list[0]), 97);
    assert_eq!(second["more"], true);
    let last = children(&mut client, &items, 200, 100);
    let list = last["variables"].as_array().unwrap();
    assert_eq!(list.len(), 53);
    assert_eq!(list[52]["name"], "[249]");
    assert_eq!(number(&list[52]), 249);
    assert_eq!(last["more"], false);
    // No more than a page at once.
    let capped = children(&mut client, &items, 0, 1000);
    assert_eq!(capped["variables"].as_array().unwrap().len(), 100);

    // The caller's frame has its own locals.
    let frames = client.top_frames(&thread);
    let scopes = client.ok("scopes", json!({"frameId": frames[1]["id"]}));
    let reference = scopes["scopes"][0]["variablesReference"].clone();
    let main_locals = client.ok("variables", json!({"variablesReference": reference}));
    let main_locals = main_locals["variables"].as_array().unwrap();
    assert_eq!(number(find(main_locals, "result")), 45);
    assert_eq!(find(main_locals, "mode")["value"], "\"inspect\"");

    client.ok("continue", json!({"threadId": thread}));
    assert_eq!(client.event("exited")["exitCode"], 7);
    client.event("terminated");
    client.ok("disconnect", json!({}));
    client.wait_exit();
}

#[test]
fn an_unreal_natvis_that_cannot_be_adapted_is_told_and_loaded_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Unreal.natvis");
    let point = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/point.natvis");
    std::fs::copy(point, &path).unwrap();
    // The host takes the variables of `env`: no folder for its copy.
    let nowhere = dir.path().join("nowhere");
    let mut client = Client::start();
    client.ok(
        "setBreakpoints",
        json!({"source": {"path": source_path()}, "breakpoints": [{"line": mark("inspect_values")}]}),
    );
    client.launch_with(
        "inspect",
        json!({"natvis": [path], "env": {"TMP": nowhere, "TEMP": nowhere}}),
    );
    let output = client.event("output");
    assert_eq!(output["category"], "important", "{output}");
    let text = output["output"].as_str().unwrap();
    assert!(text.contains("could not be adapted"), "{text}");
    client.ok("configurationDone", json!({}));
    let thread = client.stopped()["threadId"].clone();
    assert_eq!(find(&client.locals(&thread), "p")["value"], "(2, 3)");
    client.ok("disconnect", json!({}));
    client.wait_exit();
}

#[test]
fn a_breakpoint_set_while_running_after_a_stop_is_silent() {
    let (mut client, thread) = at_the_slow_line();
    client.ok("continue", json!({"threadId": thread}));
    std::thread::sleep(Duration::from_millis(50));
    client.ok("threads", json!({}));
    std::thread::sleep(Duration::from_millis(250));
    let set = client.ok(
        "setBreakpoints",
        json!({"source": {"path": source_path()}, "breakpoints": [{"line": mark("slow_after")}]}),
    );
    assert_eq!(set["breakpoints"][0]["verified"], true);
    assert_eq!(client.stopped()["reason"], "breakpoint");
    client.ok("continue", json!({"threadId": thread}));
    assert_eq!(client.event("exited")["exitCode"], 7);
}

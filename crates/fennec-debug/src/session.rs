//! The pure parts of a debug session as Fennec runs it: its phases and the
//! events of the debug host it follows. The session itself (host process,
//! client, UI events) is `app/src-tauri/src/session/debug.rs`.

use serde_json::Value;

/// Where a debug session is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    /// No session (the module holds only its breakpoints).
    #[default]
    None,
    /// The host is starting, launching or attaching, breakpoints are sent.
    Starting,
    /// The debuggee runs.
    Running,
    /// The debuggee is stopped (breakpoint, step, pause, exception).
    Paused,
    /// Stop or detach asked, or the host failed: waiting for it to end.
    Ending,
}

/// What happens to a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// A session is asked for.
    Start,
    /// `configurationDone` answered: the debuggee runs.
    Configured,
    /// A `stopped` event.
    Stopped,
    /// A `continued` event.
    Continued,
    /// Stop / detach asked, or an error: the session is being ended.
    End,
    /// The host ended (or is gone).
    Ended,
}

impl Phase {
    /// The phase after `step`; `None` when the step does not apply (a
    /// second start, a stop while ending...) and nothing changes.
    pub fn next(self, step: Step) -> Option<Phase> {
        use Phase as P;
        match (self, step) {
            (P::None, Step::Start) => Some(P::Starting),
            (P::Starting, Step::Configured) => Some(P::Running),
            // A breakpoint can be hit before `configurationDone` is answered.
            (P::Starting | P::Running, Step::Stopped) => Some(P::Paused),
            (P::Paused, Step::Continued) => Some(P::Running),
            (P::Starting | P::Running | P::Paused, Step::End) => Some(P::Ending),
            (P::Starting | P::Running | P::Paused | P::Ending, Step::Ended) => Some(P::None),
            _ => None,
        }
    }

    /// A session exists (from its start until the host has ended).
    pub fn is_active(self) -> bool {
        self != Phase::None
    }
}

/// An event of the debug host, read from its DAP body.
#[derive(Debug, Clone, PartialEq)]
pub enum HostEvent {
    Initialized,
    /// The debuggee's process id.
    Process {
        pid: u32,
    },
    Stopped {
        thread_id: i64,
        /// `breakpoint`, `step`, `pause`, `exception`...
        reason: String,
        /// `Debug break`, `Access violation (0xC0000005)`...
        description: Option<String>,
        /// More detail (the address of an exception).
        text: Option<String>,
    },
    Continued,
    /// A breakpoint changed (bound in a module just loaded).
    Breakpoint(BreakpointState),
    /// Output of the debuggee (`OutputDebugString`) or of the host.
    Output {
        category: String,
        text: String,
    },
    Exited {
        code: i64,
    },
    Terminated,
    /// Anything else, by name.
    Other(String),
}

/// A breakpoint as the host reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakpointState {
    pub id: Option<i64>,
    pub verified: bool,
    /// Where it is bound (the next line with code), else as asked.
    pub line: Option<u32>,
    /// Why it is not bound.
    pub message: Option<String>,
}

impl BreakpointState {
    pub fn parse(bp: &Value) -> BreakpointState {
        BreakpointState {
            id: bp.get("id").and_then(Value::as_i64),
            verified: bp.get("verified").and_then(Value::as_bool) == Some(true),
            line: bp
                .get("line")
                .and_then(Value::as_u64)
                .and_then(|l| u32::try_from(l).ok()),
            message: str_of(bp, "message"),
        }
    }
}

fn str_of(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_string)
}

impl HostEvent {
    pub fn parse(event: &str, body: &Value) -> HostEvent {
        match event {
            "initialized" => HostEvent::Initialized,
            "process" => match body
                .get("systemProcessId")
                .and_then(Value::as_u64)
                .and_then(|p| u32::try_from(p).ok())
            {
                Some(pid) => HostEvent::Process { pid },
                None => HostEvent::Other(event.into()),
            },
            "stopped" => HostEvent::Stopped {
                thread_id: body.get("threadId").and_then(Value::as_i64).unwrap_or(0),
                reason: str_of(body, "reason").unwrap_or_else(|| "unknown".into()),
                description: str_of(body, "description"),
                text: str_of(body, "text"),
            },
            "continued" => HostEvent::Continued,
            "breakpoint" => match body.get("breakpoint") {
                Some(bp) => HostEvent::Breakpoint(BreakpointState::parse(bp)),
                None => HostEvent::Other(event.into()),
            },
            "output" => HostEvent::Output {
                category: str_of(body, "category").unwrap_or_else(|| "console".into()),
                text: str_of(body, "output").unwrap_or_default(),
            },
            "exited" => HostEvent::Exited {
                code: body.get("exitCode").and_then(Value::as_i64).unwrap_or(-1),
            },
            "terminated" => HostEvent::Terminated,
            other => HostEvent::Other(other.into()),
        }
    }
}

/// Lines of an `output` event: split on line ends, the last one dropped when
/// empty (output usually ends with a line end).
pub fn output_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_session_starts_runs_pauses_and_ends() {
        let mut p = Phase::None;
        for (step, want) in [
            (Step::Start, Phase::Starting),
            (Step::Configured, Phase::Running),
            (Step::Stopped, Phase::Paused),
            (Step::Continued, Phase::Running),
            (Step::Stopped, Phase::Paused),
            (Step::End, Phase::Ending),
            (Step::Ended, Phase::None),
        ] {
            p = p.next(step).unwrap_or_else(|| panic!("{p:?} + {step:?}"));
            assert_eq!(p, want, "after {step:?}");
        }
    }

    #[test]
    fn steps_that_do_not_apply_change_nothing() {
        // One session at a time.
        for p in [
            Phase::Starting,
            Phase::Running,
            Phase::Paused,
            Phase::Ending,
        ] {
            assert_eq!(p.next(Step::Start), None, "{p:?}");
        }
        // Nothing to end without a session; ending twice is one end.
        assert_eq!(Phase::None.next(Step::End), None);
        assert_eq!(Phase::None.next(Step::Ended), None);
        assert_eq!(Phase::Ending.next(Step::End), None);
        // While ending, the host's last stops and resumes are ignored.
        assert_eq!(Phase::Ending.next(Step::Stopped), None);
        assert_eq!(Phase::Ending.next(Step::Continued), None);
        // A `configurationDone` answer after a stop keeps it paused.
        assert_eq!(Phase::Paused.next(Step::Configured), None);
        assert_eq!(Phase::Running.next(Step::Continued), None);
    }

    #[test]
    fn a_breakpoint_before_the_configuration_answer_pauses() {
        assert_eq!(Phase::Starting.next(Step::Stopped), Some(Phase::Paused));
    }

    #[test]
    fn every_session_can_end_at_any_moment() {
        for p in [Phase::Starting, Phase::Running, Phase::Paused] {
            assert_eq!(p.next(Step::End), Some(Phase::Ending));
            assert_eq!(
                p.next(Step::Ended),
                Some(Phase::None),
                "host died while {p:?}"
            );
            assert!(p.is_active());
        }
        assert!(!Phase::None.is_active());
    }

    #[test]
    fn host_events_are_read_from_their_bodies() {
        assert_eq!(
            HostEvent::parse(
                "stopped",
                &json!({"reason": "exception", "threadId": 12,
                        "description": "Debug break", "allThreadsStopped": true})
            ),
            HostEvent::Stopped {
                thread_id: 12,
                reason: "exception".into(),
                description: Some("Debug break".into()),
                text: None,
            }
        );
        assert_eq!(
            HostEvent::parse("process", &json!({"systemProcessId": 4242})),
            HostEvent::Process { pid: 4242 }
        );
        assert_eq!(
            HostEvent::parse("exited", &json!({"exitCode": 7})),
            HostEvent::Exited { code: 7 }
        );
        assert_eq!(
            HostEvent::parse("output", &json!({"output": "x\n"})),
            HostEvent::Output {
                category: "console".into(),
                text: "x\n".into()
            }
        );
        assert_eq!(
            HostEvent::parse(
                "breakpoint",
                &json!({"reason": "changed",
                        "breakpoint": {"id": 3, "verified": true, "line": 41}})
            ),
            HostEvent::Breakpoint(BreakpointState {
                id: Some(3),
                verified: true,
                line: Some(41),
                message: None
            })
        );
        assert_eq!(
            HostEvent::parse("terminated", &Value::Null),
            HostEvent::Terminated
        );
        assert_eq!(
            HostEvent::parse("module", &json!({})),
            HostEvent::Other("module".into())
        );
    }

    #[test]
    fn output_is_cut_into_lines() {
        assert_eq!(output_lines("a\r\nb\n"), ["a", "b"]);
        assert_eq!(output_lines("no end"), ["no end"]);
        assert_eq!(output_lines("a\n\nb"), ["a", "", "b"]);
        assert!(output_lines("").is_empty());
    }
}

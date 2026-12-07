//! Live Coding compiles as the editor log reports them. The messages are the
//! ones `FLiveCodingModule` writes (Developer/Windows/LiveCoding).

/// A step of a Live Coding compile found in an editor log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveCodingEvent {
    Started,
    Succeeded,
    NoChanges,
    Cancelled,
    Failed,
}

impl LiveCodingEvent {
    /// Whether the compile is over.
    pub fn is_end(self) -> bool {
        self != Self::Started
    }
}

/// Reads one editor log line; `None` unless it starts or ends a compile.
pub fn parse_live_coding_line(line: &str) -> Option<LiveCodingEvent> {
    let (_, rest) = line.split_once("LogLiveCoding: ")?;
    // `Display: `, `Warning: ` or `Error: ` before the message.
    let message = rest.split_once(": ").map_or(rest, |(_, m)| m).trim_end();
    if message.starts_with("Starting Live Coding compile") {
        Some(LiveCodingEvent::Started)
    } else if message.starts_with("Live coding succeeded") {
        Some(if message.contains("no code changes detected") {
            LiveCodingEvent::NoChanges
        } else {
            LiveCodingEvent::Succeeded
        })
    } else if message.starts_with("Live coding canceled") {
        Some(LiveCodingEvent::Cancelled)
    } else if message.starts_with("Live coding failed") {
        Some(LiveCodingEvent::Failed)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use LiveCodingEvent::*;

    #[test]
    fn reads_the_steps_of_a_compile() {
        let cases = [
            (
                "[2026.12.07-10.00.00:000][  0]LogLiveCoding: Display: Starting Live Coding compile.",
                Some(Started),
            ),
            (
                "[2026.12.07-10.00.09:000][ 12]LogLiveCoding: Display: Live coding succeeded",
                Some(Succeeded),
            ),
            (
                "LogLiveCoding: Warning: Live coding succeeded, data type changes may cause packaging to fail if assets reference the new or updated data types",
                Some(Succeeded),
            ),
            (
                "LogLiveCoding: Display: Live coding succeeded, no code changes detected",
                Some(NoChanges),
            ),
            (
                "LogLiveCoding: Error: Live coding canceled",
                Some(Cancelled),
            ),
            (
                "LogLiveCoding: Error: Live coding failed, please see Live console for more information",
                Some(Failed),
            ),
            (
                "LogLiveCoding: Display: Waiting for console to start.",
                None,
            ),
            ("LogTemp: Display: Live coding succeeded", None),
        ];
        for (line, want) in cases {
            assert_eq!(parse_live_coding_line(line), want, "{line}");
        }
    }

    #[test]
    fn only_the_start_is_not_an_end() {
        assert!(!Started.is_end());
        assert!(
            [Succeeded, NoChanges, Cancelled, Failed]
                .iter()
                .all(|e| e.is_end())
        );
    }
}

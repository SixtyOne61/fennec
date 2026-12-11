//! The process a `launch` request starts: its arguments and its command
//! line, built the way `CreateProcess` reads it.

use serde_json::Value;

/// One argument quoted for the Microsoft C runtime's parser (what
/// `CommandLineToArgvW` and Rust's `std::env::args` undo): quotes only when
/// needed, backslashes doubled only before a quote.
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{0b}', '"']) {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// `program` and `args` as one command line. The program is always quoted
/// (its path may hold spaces; a quote cannot appear in a Windows path).
pub fn command_line(program: &str, args: &[String]) -> String {
    let mut line = format!("\"{program}\"");
    for arg in args {
        line.push(' ');
        line.push_str(&quote_arg(arg));
    }
    line
}

/// The arguments of a `launch` request.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LaunchArgs {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    /// Variables to set (`None`: to remove) on top of the host's
    /// environment.
    pub env: Vec<(String, Option<String>)>,
}

impl LaunchArgs {
    pub fn parse(arguments: &Value) -> Result<LaunchArgs, String> {
        let program = arguments
            .get("program")
            .and_then(Value::as_str)
            .filter(|p| !p.trim().is_empty())
            .ok_or("launch: `program` is missing")?
            .to_string();
        let args = match arguments.get("args") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => items
                .iter()
                .map(|a| {
                    a.as_str()
                        .map(str::to_string)
                        .ok_or("launch: `args` must be strings")
                })
                .collect::<Result<_, _>>()?,
            Some(_) => return Err("launch: `args` must be an array".into()),
        };
        let cwd = arguments
            .get("cwd")
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty())
            .map(str::to_string);
        let env = match arguments.get("env") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Object(map)) => map
                .iter()
                .map(|(k, v)| match v {
                    Value::Null => Ok((k.clone(), None)),
                    Value::String(s) => Ok((k.clone(), Some(s.clone()))),
                    _ => Err(format!("launch: `env.{k}` must be a string or null")),
                })
                .collect::<Result<_, _>>()?,
            Some(_) => return Err("launch: `env` must be an object".into()),
        };
        Ok(LaunchArgs {
            program,
            args,
            cwd,
            env,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn quotes_only_what_needs_it() {
        assert_eq!(quote_arg("plain"), "plain");
        assert_eq!(quote_arg(r"C:\a\b"), r"C:\a\b");
        assert_eq!(quote_arg(""), r#""""#);
        assert_eq!(quote_arg("two words"), r#""two words""#);
        assert_eq!(quote_arg(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote_arg(r"C:\with space\"), r#""C:\with space\\""#);
        assert_eq!(quote_arg(r#"a\"b"#), r#""a\\\"b""#);
    }

    #[test]
    fn command_line_quotes_the_program() {
        assert_eq!(
            command_line(
                r"C:\Program Files\UE\UnrealEditor.exe",
                &["C:/P/My Game.uproject".into(), "-log".into()]
            ),
            r#""C:\Program Files\UE\UnrealEditor.exe" "C:/P/My Game.uproject" -log"#
        );
    }

    #[test]
    fn parses_launch_arguments() {
        let args = LaunchArgs::parse(&json!({
            "program": r"C:\g.exe", "args": ["-a", "b c"], "cwd": r"C:\w",
            "env": {"X": "1", "Y": null}
        }))
        .unwrap();
        assert_eq!(args.program, r"C:\g.exe");
        assert_eq!(args.args, vec!["-a", "b c"]);
        assert_eq!(args.cwd.as_deref(), Some(r"C:\w"));
        assert_eq!(
            args.env,
            vec![
                ("X".to_string(), Some("1".to_string())),
                ("Y".to_string(), None)
            ]
        );
        assert!(LaunchArgs::parse(&json!({})).is_err());
        assert!(LaunchArgs::parse(&json!({"program": "x", "args": [1]})).is_err());
        assert!(LaunchArgs::parse(&json!({"program": "x", "env": {"A": 1}})).is_err());
    }
}

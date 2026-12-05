//! "Ask the external agent": the command line of the configured agent.
//!
//! The template is split into arguments once ([`split_template`]), then
//! each placeholder is replaced inside its own argument, in one pass, by a
//! path or a number ([`agent_command`]). A value is never split again nor
//! scanned for placeholders, and no shell ever reads the result: the
//! context itself goes in a file, only its path goes on the command line.

use crate::ExternalAgent;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Settings > General > "External agent". `None` (the default) hides the
/// hand-off button.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum AgentPreset {
    #[default]
    None,
    /// Claude Code.
    Claude,
    /// Codex CLI.
    Codex,
    Custom,
}

/// Template of the Claude Code preset.
pub const CLAUDE_TEMPLATE: &str = r#"claude "Read {contextFile} and help me with it.""#;
/// Template of the Codex CLI preset.
pub const CODEX_TEMPLATE: &str = r#"codex "Read {contextFile} and help me with it.""#;

/// What the placeholders stand for. `file` and `line` exist only for
/// targets that have them (an error without a location has neither).
#[derive(Debug, Clone, Copy)]
pub struct AgentValues<'a> {
    /// `{contextFile}`: the context written for the agent.
    pub context_file: &'a Path,
    /// `{root}`: the project root.
    pub root: &'a Path,
    /// `{file}`: the file of the target, absolute.
    pub file: Option<&'a Path>,
    /// `{line}`: the line of the target, from 1.
    pub line: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TemplateError {
    #[error("no external agent is configured")]
    NotConfigured,
    #[error("the agent command is empty")]
    Empty,
    #[error("the agent command has an unclosed quote")]
    UnclosedQuote,
    #[error("unknown placeholder {{{0}}} in the agent command")]
    UnknownPlaceholder(String),
    #[error("the agent command uses {{{0}}}, which this target does not have")]
    Missing(&'static str),
}

/// The template of `agent`: its preset's, or the custom command. `None`
/// when no agent is configured.
pub fn agent_template(agent: &ExternalAgent) -> Option<&str> {
    match agent.preset {
        AgentPreset::None => None,
        AgentPreset::Claude => Some(CLAUDE_TEMPLATE),
        AgentPreset::Codex => Some(CODEX_TEMPLATE),
        AgentPreset::Custom => Some(agent.command.as_str()),
    }
}

/// Splits a command template into arguments: whitespace separates them,
/// double quotes group words and are removed, `""` inside quotes is a
/// literal quote, and a backslash is an ordinary character (Windows paths).
/// `""` alone is an empty argument.
pub fn split_template(template: &str) -> Result<Vec<String>, TemplateError> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut started = false;
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cur.push('"');
            }
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            c => {
                cur.push(c);
                started = true;
            }
        }
    }
    if quoted {
        return Err(TemplateError::UnclosedQuote);
    }
    if started {
        out.push(cur);
    }
    if out.first().is_none_or(|p| p.trim().is_empty()) {
        return Err(TemplateError::Empty);
    }
    Ok(out)
}

/// Replaces the placeholders of one argument, in a single left-to-right
/// pass: a substituted value is never scanned again. `{name}` with a name
/// that is not a placeholder is an error; a brace not followed by a name
/// and `}` stays as it is.
fn substitute(arg: &str, values: &AgentValues) -> Result<String, TemplateError> {
    let mut out = String::with_capacity(arg.len());
    let mut rest = arg;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let name_len = after
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(after.len());
        if name_len == 0 || !after[name_len..].starts_with('}') {
            out.push('{');
            rest = after;
            continue;
        }
        let name = &after[..name_len];
        match name {
            "contextFile" => out.push_str(&values.context_file.to_string_lossy()),
            "root" => out.push_str(&values.root.to_string_lossy()),
            "file" => {
                let file = values.file.ok_or(TemplateError::Missing("file"))?;
                out.push_str(&file.to_string_lossy());
            }
            "line" => {
                let line = values.line.ok_or(TemplateError::Missing("line"))?;
                out.push_str(&line.to_string());
            }
            _ => return Err(TemplateError::UnknownPlaceholder(name.to_string())),
        }
        rest = &after[name_len + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The command of the configured agent for one hand-off: the program first,
/// then its arguments, placeholders replaced.
pub fn agent_command(
    agent: &ExternalAgent,
    values: &AgentValues,
) -> Result<Vec<String>, TemplateError> {
    let template = agent_template(agent).ok_or(TemplateError::NotConfigured)?;
    split_template(template)?
        .iter()
        .map(|arg| substitute(arg, values))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn agent(preset: AgentPreset, command: &str) -> ExternalAgent {
        ExternalAgent {
            preset,
            command: command.into(),
        }
    }

    fn values<'a>(ctx: &'a Path, root: &'a Path) -> AgentValues<'a> {
        AgentValues {
            context_file: ctx,
            root,
            file: None,
            line: None,
        }
    }

    #[test]
    fn splits_on_whitespace_and_keeps_quoted_words() {
        assert_eq!(
            split_template(r#"  a   "b c"  d"e f"g "" "#).unwrap(),
            vec!["a", "b c", "de fg", ""]
        );
        assert_eq!(
            split_template("a\tb\nc").unwrap(),
            vec!["a", "b", "c"],
            "tabs and newlines separate too"
        );
    }

    #[test]
    fn backslashes_are_plain_and_doubled_quotes_are_literal() {
        assert_eq!(
            split_template(r#""C:\Program Files\Agent\" x\y "say ""hi""""#).unwrap(),
            vec![r"C:\Program Files\Agent\", r"x\y", r#"say "hi""#]
        );
    }

    #[test]
    fn rejects_unclosed_quotes_and_empty_commands() {
        assert_eq!(
            split_template(r#"agent "open"#),
            Err(TemplateError::UnclosedQuote)
        );
        assert_eq!(split_template("   "), Err(TemplateError::Empty));
        assert_eq!(split_template(r#""" x"#), Err(TemplateError::Empty));
    }

    #[test]
    fn presets() {
        let ctx = Path::new(r"C:\Temp\fennec\context-1.md");
        let root = Path::new(r"D:\Game");
        assert_eq!(
            agent_command(&agent(AgentPreset::Claude, "ignored"), &values(ctx, root)).unwrap(),
            vec![
                "claude",
                r"Read C:\Temp\fennec\context-1.md and help me with it."
            ]
        );
        assert_eq!(
            agent_command(&agent(AgentPreset::Codex, ""), &values(ctx, root)).unwrap()[0],
            "codex"
        );
        assert_eq!(
            agent_command(&agent(AgentPreset::None, "claude"), &values(ctx, root)),
            Err(TemplateError::NotConfigured)
        );
        assert_eq!(
            agent_command(&agent(AgentPreset::Custom, " "), &values(ctx, root)),
            Err(TemplateError::Empty)
        );
    }

    #[test]
    fn placeholders_are_replaced_inside_their_argument() {
        let ctx = PathBuf::from(r"C:\Temp\fennec\context-1.md");
        let root = PathBuf::from(r"D:\My Game");
        let file = PathBuf::from(r"D:\My Game\Source\A B.cpp");
        let v = AgentValues {
            context_file: &ctx,
            root: &root,
            file: Some(&file),
            line: Some(42),
        };
        let a = agent(
            AgentPreset::Custom,
            r#""C:\Tools\my agent.exe" --cwd {root} --at {file}:{line} --context={contextFile} {} {x {1}"#,
        );
        assert_eq!(
            agent_command(&a, &v).unwrap(),
            vec![
                r"C:\Tools\my agent.exe",
                "--cwd",
                r"D:\My Game",
                "--at",
                r"D:\My Game\Source\A B.cpp:42",
                r"--context=C:\Temp\fennec\context-1.md",
                "{}",
                "{x",
                "{1}",
            ]
        );
    }

    #[test]
    fn unknown_and_missing_placeholders_are_errors() {
        let ctx = Path::new("c.md");
        let root = Path::new("r");
        assert_eq!(
            agent_command(
                &agent(AgentPreset::Custom, "agent {column}"),
                &values(ctx, root)
            ),
            Err(TemplateError::UnknownPlaceholder("column".into()))
        );
        assert_eq!(
            agent_command(
                &agent(AgentPreset::Custom, "agent {file}"),
                &values(ctx, root)
            ),
            Err(TemplateError::Missing("file"))
        );
        assert_eq!(
            agent_command(
                &agent(AgentPreset::Custom, "agent -l {line}"),
                &values(ctx, root)
            ),
            Err(TemplateError::Missing("line"))
        );
    }

    /// Values are substituted once: a path holding quotes, spaces, shell
    /// characters or placeholder names stays one argument, unchanged.
    #[test]
    fn hostile_values_stay_one_argument_and_are_not_rescanned() {
        let hostile = "C:\\a \"b\" & c | d % e ^ f\n{line} {root};g";
        let ctx = PathBuf::from(hostile);
        let root = PathBuf::from("{contextFile}&calc");
        let v = AgentValues {
            context_file: &ctx,
            root: &root,
            file: None,
            line: Some(7),
        };
        let a = agent(AgentPreset::Custom, "agent {contextFile} --root={root}");
        assert_eq!(
            agent_command(&a, &v).unwrap(),
            vec![
                "agent".to_string(),
                hostile.to_string(),
                "--root={contextFile}&calc".to_string(),
            ]
        );
    }
}

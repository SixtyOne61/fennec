//! What the model is shown (spec, "What can be explained"): the code to
//! explain plus what the index knows around it, within the context budget.
//!
//! - a symbol: its body, then the declarations of the types and functions it
//!   uses;
//! - a file: its outline, then the start of the file;
//! - an error: the message, about 40 lines around its location, then the
//!   declarations of the symbols it names;
//! - a selection: its whole lines, the definition around it, then the
//!   declarations of the symbols it names (the engine's too, when its
//!   headers are attached);
//! - a question: the chunks semantic search ranks best for it, in their
//!   order, each with its path and lines.
//!
//! Lines are numbered (`87: code`) so the answer can cite `file:line`.
//! Files are project files, or engine files written `Engine/...` (relative
//! to the folder that contains `Engine/`), as the index gives them.

use fennec_index::{Symbol, SymbolHit, SymbolKind};
use regex::Regex;
use serde::Serialize;
use std::collections::HashSet;
use std::sync::LazyLock;

/// The context budget of an explanation, in tokens (spec).
pub const CONTEXT_TOKENS: usize = 8_000;
/// Source code costs about one token per three characters; the budget is
/// kept in characters so no tokenizer is needed.
const CHARS_PER_TOKEN: usize = 3;
pub const CONTEXT_CHARS: usize = CONTEXT_TOKENS * CHARS_PER_TOKEN;

/// Share of the budget a symbol's body can take: the rest is for the
/// declarations it uses.
const BODY_SHARE: usize = 75;
/// Declarations added to a symbol or an error, and the lines of each.
const MAX_DECLARATIONS: usize = 8;
const DECLARATION_LINES: u32 = 14;
/// Identifiers looked up in the index for one explanation.
const MAX_LOOKUPS: usize = 60;
/// Lines each side of an error's location.
const ERROR_WINDOW: u32 = 20;
/// Definitions listed in the outline of a file.
const MAX_OUTLINE: usize = 80;
/// The longest error message kept, in characters.
const MAX_MESSAGE_CHARS: usize = 4_000;
/// Chunks of the semantic search given to a question, best first.
pub const QUESTION_PASSAGES: usize = 10;
/// The longest question kept, in characters.
const MAX_QUESTION_CHARS: usize = 1_000;

/// What the project and its index give to the builders.
pub trait CodeSource {
    /// The text of a project file (relative path, `/`-separated), or of an
    /// engine file (`Engine/...`) when the engine headers are attached.
    fn read(&self, file: &str) -> Option<String>;
    fn symbols_in_file(&self, file: &str) -> Vec<Symbol>;
    /// Every symbol called exactly `name`.
    fn symbols_named(&self, name: &str) -> Vec<SymbolHit>;
    /// The project file a path written in a message points at (absolute,
    /// or relative to some folder of the project); `None` when it is not
    /// one of the project's files.
    fn resolve(&self, path: &str) -> Option<String>;
}

/// What to explain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The definition at `line` of `file` (the cursor, or a click in the
    /// outline): the innermost one that holds it.
    Symbol {
        file: String,
        line: u32,
    },
    File {
        file: String,
    },
    /// An error or a log line, as text.
    Error {
        message: String,
    },
    /// Lines `start_line..=end_line` of `file` (from 1, whole lines): the
    /// viewer's selection.
    Selection {
        file: String,
        start_line: u32,
        end_line: u32,
    },
    /// A question about the project, answered from `passages`: the chunks
    /// semantic search ranks best for it, best first (only the first
    /// [`QUESTION_PASSAGES`] are used).
    Question {
        text: String,
        passages: Vec<Passage>,
    },
}

/// A chunk found by semantic search, as a question's context shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    /// Relative to the project, `/`-separated.
    pub file: String,
    /// The chunk's lines, from 1.
    pub line: u32,
    pub end_line: u32,
    /// Qualified name, or the file name for a window of a text file.
    pub name: String,
    /// `SymbolKind::as_str()` or `window`.
    pub kind: String,
}

impl From<&crate::pipeline::SemanticHit> for Passage {
    fn from(hit: &crate::pipeline::SemanticHit) -> Self {
        Self {
            file: hit.file.clone(),
            line: hit.line,
            end_line: hit.end_line,
            name: hit.name.clone(),
            kind: hit.kind.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TargetKind {
    Symbol,
    File,
    Error,
    Selection,
    Question,
}

/// The context of one explanation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Context {
    pub kind: TargetKind,
    /// What is being explained, for the panel's header: a qualified name, a
    /// path, the first line of an error.
    pub title: String,
    /// The code and declarations shown to the model, within the budget.
    pub text: String,
    /// Something was cut to fit the budget.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ContextError {
    #[error("{0}: no such file in the project")]
    NoFile(String),
    #[error("no definition at {file}:{line}")]
    NoSymbol { file: String, line: u32 },
    #[error("nothing to explain")]
    Empty,
}

pub fn build(source: &dyn CodeSource, target: &Target) -> Result<Context, ContextError> {
    match target {
        Target::Symbol { file, line } => symbol_context(source, file, *line),
        Target::File { file } => file_context(source, file),
        Target::Error { message } => error_context(source, message),
        Target::Selection {
            file,
            start_line,
            end_line,
        } => selection_context(source, file, *start_line, *end_line),
        Target::Question { text, passages } => question_context(source, text, passages),
    }
}

/// What is left of the budget, in characters.
struct Budget {
    left: usize,
    truncated: bool,
}

impl Budget {
    fn new() -> Self {
        Self {
            left: CONTEXT_CHARS,
            truncated: false,
        }
    }

    /// `text` cut at a line boundary to fit `limit` characters (and the
    /// budget); spends what it keeps.
    fn take(&mut self, text: &str, limit: usize) -> String {
        let limit = limit.min(self.left);
        let kept = fit(text, limit);
        if kept.len() < text.len() {
            self.truncated = true;
        }
        self.left -= kept.chars().count();
        kept
    }
}

/// The longest run of whole lines of `text` within `limit` characters (a
/// first line longer than that is cut).
fn fit(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for line in text.split_inclusive('\n') {
        let n = line.chars().count();
        if used + n > limit {
            if out.is_empty() {
                out = line.chars().take(limit).collect();
            }
            break;
        }
        out.push_str(line);
        used += n;
    }
    out.trim_end_matches('\n').to_string()
}

/// `text` lines `first..=last` (1-based, clamped), each as `N: line`.
fn numbered(text: &str, first: u32, last: u32) -> String {
    let first = first.max(1);
    text.lines()
        .enumerate()
        .map(|(i, l)| (i as u32 + 1, l))
        .filter(|(n, _)| (first..=last).contains(n))
        .map(|(n, l)| format!("{n}: {}", l.trim_end_matches('\r')))
        .collect::<Vec<_>>()
        .join("\n")
}

fn is_callable_or_type(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Class
            | SymbolKind::Struct
            | SymbolKind::Union
            | SymbolKind::Enum
            | SymbolKind::Function
            | SymbolKind::Method
            | SymbolKind::Interface
            | SymbolKind::Typedef
            | SymbolKind::Macro
    )
}

fn symbol_context(source: &dyn CodeSource, file: &str, line: u32) -> Result<Context, ContextError> {
    let text = source
        .read(file)
        .ok_or_else(|| ContextError::NoFile(file.to_string()))?;
    let symbol = source
        .symbols_in_file(file)
        .into_iter()
        .filter(|s| s.is_definition && is_callable_or_type(s.kind))
        .filter(|s| s.line <= line && line <= s.end_line)
        .min_by_key(|s| s.end_line - s.line)
        .ok_or(ContextError::NoSymbol {
            file: file.to_string(),
            line,
        })?;
    let mut budget = Budget::new();
    let mut out = format!(
        "Symbol: {} ({}), {file}:{}-{}\n\n",
        symbol.qualified_name,
        symbol.kind.as_str(),
        symbol.line,
        symbol.end_line
    );
    budget.left = budget.left.saturating_sub(out.chars().count());
    let body = numbered(&text, symbol.line, symbol.end_line);
    out.push_str(&budget.take(&body, CONTEXT_CHARS * BODY_SHARE / 100));
    let declarations = declarations(
        source,
        &body,
        &[&symbol.name],
        Some(file),
        is_engine_file(file),
        &mut budget,
    );
    if !declarations.is_empty() {
        out.push_str("\n\nDeclarations of the types and functions it uses:\n\n");
        out.push_str(&declarations);
    }
    Ok(Context {
        kind: TargetKind::Symbol,
        title: symbol.qualified_name,
        text: out,
        truncated: budget.truncated,
    })
}

fn file_context(source: &dyn CodeSource, file: &str) -> Result<Context, ContextError> {
    let text = source
        .read(file)
        .ok_or_else(|| ContextError::NoFile(file.to_string()))?;
    let total = text.lines().count() as u32;
    let mut budget = Budget::new();
    let mut out = format!("File: {file} ({total} lines)\n\n");
    budget.left = budget.left.saturating_sub(out.chars().count());
    let outline: Vec<String> = source
        .symbols_in_file(file)
        .into_iter()
        .filter(|s| s.is_definition && is_callable_or_type(s.kind))
        .take(MAX_OUTLINE)
        .map(|s| format!("{} {} (line {})", s.kind.as_str(), s.qualified_name, s.line))
        .collect();
    if !outline.is_empty() {
        // The outline is at most a third of the budget: the code matters more.
        let outline = budget.take(&outline.join("\n"), CONTEXT_CHARS / 3);
        out.push_str("Outline:\n");
        out.push_str(&outline);
        out.push_str("\n\n");
    }
    out.push_str("Start of the file:\n");
    let start = numbered(&text, 1, total);
    out.push_str(&budget.take(&start, usize::MAX));
    Ok(Context {
        kind: TargetKind::File,
        title: file.to_string(),
        text: out,
        truncated: budget.truncated,
    })
}

fn error_context(source: &dyn CodeSource, message: &str) -> Result<Context, ContextError> {
    let message = message.trim();
    if message.is_empty() {
        return Err(ContextError::Empty);
    }
    let message: String = message.chars().take(MAX_MESSAGE_CHARS).collect();
    let mut budget = Budget::new();
    let mut out = format!("Error:\n{message}\n");
    budget.left = budget.left.saturating_sub(out.chars().count());
    let mut skip_file = None;
    if let Some((file, line)) = locate(source, &message)
        && let Some(text) = source.read(&file)
    {
        let around = numbered(
            &text,
            line.saturating_sub(ERROR_WINDOW),
            line + ERROR_WINDOW,
        );
        out.push_str(&format!("\nCode around {file}:{line}:\n"));
        out.push_str(&budget.take(&around, CONTEXT_CHARS * BODY_SHARE / 100));
        out.push('\n');
        skip_file = Some(file);
    }
    let declarations = declarations(
        source,
        &message,
        &[],
        skip_file.as_deref(),
        false,
        &mut budget,
    );
    if !declarations.is_empty() {
        out.push_str("\nDeclarations of the symbols it names:\n\n");
        out.push_str(&declarations);
    }
    let title: String = message
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(100)
        .collect();
    Ok(Context {
        kind: TargetKind::Error,
        title,
        text: out.trim_end().to_string(),
        truncated: budget.truncated,
    })
}

fn selection_context(
    source: &dyn CodeSource,
    file: &str,
    start_line: u32,
    end_line: u32,
) -> Result<Context, ContextError> {
    let text = source
        .read(file)
        .ok_or_else(|| ContextError::NoFile(file.to_string()))?;
    let total = text.lines().count() as u32;
    // Whole lines, in order, within the file.
    let first = start_line.min(end_line).max(1);
    let last = start_line.max(end_line).min(total);
    if first > last {
        return Err(ContextError::Empty);
    }
    let lines = numbered(&text, first, last);
    if lines.lines().all(|l| {
        l.split_once(": ")
            .is_none_or(|(_, code)| code.trim().is_empty())
    }) {
        return Err(ContextError::Empty);
    }
    let range = if first == last {
        format!("{file}:{first}")
    } else {
        format!("{file}:{first}-{last}")
    };
    let mut budget = Budget::new();
    let mut out = format!(
        "Selection: {range}
"
    );
    // The definition it is in, so the model knows where these lines live.
    let around = source
        .symbols_in_file(file)
        .into_iter()
        .filter(|s| s.is_definition && is_callable_or_type(s.kind))
        .filter(|s| s.line <= first && last <= s.end_line)
        .min_by_key(|s| s.end_line - s.line);
    if let Some(s) = &around {
        out.push_str(&format!(
            "Inside: {} ({}), {file}:{}-{}\n",
            s.qualified_name,
            s.kind.as_str(),
            s.line,
            s.end_line
        ));
    }
    out.push('\n');
    budget.left = budget.left.saturating_sub(out.chars().count());
    out.push_str(&budget.take(&lines, CONTEXT_CHARS * BODY_SHARE / 100));
    let skip: Vec<&str> = around.iter().map(|s| s.name.as_str()).collect();
    let declarations = declarations(source, &lines, &skip, Some(file), true, &mut budget);
    if !declarations.is_empty() {
        out.push_str("\n\nDeclarations of the types and functions it names:\n\n");
        out.push_str(&declarations);
    }
    Ok(Context {
        kind: TargetKind::Selection,
        title: range,
        text: out,
        truncated: budget.truncated,
    })
}

fn question_context(
    source: &dyn CodeSource,
    question: &str,
    passages: &[Passage],
) -> Result<Context, ContextError> {
    let question = question.trim();
    if question.is_empty() {
        return Err(ContextError::Empty);
    }
    let question: String = question.chars().take(MAX_QUESTION_CHARS).collect();
    let mut budget = Budget::new();
    let mut out = format!("Question: {question}\n\nExcerpts of the project, best match first:\n");
    budget.left = budget.left.saturating_sub(out.chars().count());
    let mut seen = HashSet::new();
    let passages: Vec<&Passage> = passages
        .iter()
        .filter(|p| seen.insert((p.file.as_str(), p.line, p.end_line)))
        .take(QUESTION_PASSAGES)
        .collect();
    let mut shown = 0;
    for (i, p) in passages.iter().enumerate() {
        if budget.left < 200 {
            budget.truncated = true;
            break;
        }
        let Some(text) = source.read(&p.file) else {
            continue;
        };
        let code = numbered(&text, p.line, p.end_line);
        if code.is_empty() {
            continue;
        }
        let head = format!(
            "\n// {}:{}-{} {} ({})\n",
            p.file, p.line, p.end_line, p.name, p.kind
        );
        budget.left = budget.left.saturating_sub(head.chars().count());
        // Each excerpt gets at most an equal share of what is left, so the
        // last ones are not crowded out by a long first one; a short one
        // leaves the rest to those after it.
        let share = budget.left / (passages.len() - i);
        let kept = budget.take(&code, share);
        if kept.is_empty() {
            continue;
        }
        out.push_str(&head);
        out.push_str(&kept);
        out.push('\n');
        shown += 1;
    }
    if shown == 0 {
        return Err(ContextError::Empty);
    }
    let title: String = question
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(100)
        .collect();
    Ok(Context {
        kind: TargetKind::Question,
        title,
        text: out.trim_end().to_string(),
        truncated: budget.truncated,
    })
}

static AT_PAREN: LazyLock<Regex> = LazyLock::new(|| {
    // MSVC and the C# compiler: `path(12)`, `path(12,5)`.
    Regex::new(
        r#"((?:[A-Za-z]:)?[^\s()\[\]:*?"<>|]+\.(?:cpp|hpp|cc|c|h|inl|cs))\((\d+)(?:,\d+)?\)"#,
    )
    .expect("regex")
});
static AT_COLON: LazyLock<Regex> = LazyLock::new(|| {
    // Clang, gcc, UBT and stack traces: `path:12`.
    Regex::new(r#"((?:[A-Za-z]:)?[^\s()\[\]:*?"<>|]+\.(?:cpp|hpp|cc|c|h|inl|cs)):(\d+)"#)
        .expect("regex")
});
static UE_ENSURE: LazyLock<Regex> = LazyLock::new(|| {
    // Unreal: `[File:D:\Powerz\Source\X.cpp] [Line: 42]` (the path may hold spaces).
    Regex::new(r"\[File:([^\]]+)\]\s*\[Line:\s*(\d+)\]").expect("regex")
});

/// The first project file and line a message points at.
fn locate(source: &dyn CodeSource, message: &str) -> Option<(String, u32)> {
    for re in [&*UE_ENSURE, &*AT_PAREN, &*AT_COLON] {
        for c in re.captures_iter(message) {
            let line: u32 = c[2].parse().ok()?;
            if line == 0 {
                continue;
            }
            if let Some(file) = source.resolve(c[1].trim()) {
                return Some((file, line));
            }
        }
    }
    None
}

/// Words that start like a symbol but are not looked up.
const NOT_SYMBOLS: &[&str] = &[
    "Source",
    "Error",
    "Warning",
    "Script",
    "Stack",
    "Callstack",
    "Function",
    "Line",
    "File",
    "None",
    "Msg",
    "Failed",
    "Ensure",
    "Condition",
    "Fatal",
    "Assertion",
    "Unrecognized",
    "Accessed",
    "Type",
    "String",
    "Class",
    "Struct",
    "True",
    "False",
    "Super",
    "Return",
];

/// Identifiers that can name a symbol, in order of first appearance: at
/// least four characters, starting with a capital (Unreal's naming).
fn identifiers(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        let first = word.chars().next();
        if word.len() < 4
            || !first.is_some_and(|c| c.is_ascii_uppercase())
            || NOT_SYMBOLS.contains(&word)
            || word
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b == b'_' || b.is_ascii_digit())
                && word.len() < 6
        {
            continue;
        }
        if seen.insert(word) {
            out.push(word.to_string());
            if out.len() >= MAX_LOOKUPS {
                break;
            }
        }
    }
    out
}

fn is_header(file: &str) -> bool {
    matches!(
        file.rsplit('.')
            .next()
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("h" | "hpp" | "hh" | "inl")
    )
}

/// An engine file as the index writes it: `Engine/...`.
pub(crate) fn is_engine_file(file: &str) -> bool {
    file.split('/')
        .next()
        .is_some_and(|first| first.eq_ignore_ascii_case("Engine"))
}

/// The declarations of the symbols `text` names, found through the index:
/// the project's (and the engine's when `engine`, after the project's),
/// header first, at most [`DECLARATION_LINES`] lines each. `skip_names` and
/// `skip_file` leave out what is already shown.
fn declarations(
    source: &dyn CodeSource,
    text: &str,
    skip_names: &[&str],
    skip_file: Option<&str>,
    engine: bool,
    budget: &mut Budget,
) -> String {
    let mut shown: HashSet<(String, u32)> = HashSet::new();
    let mut parts = Vec::new();
    for id in identifiers(text) {
        if parts.len() >= MAX_DECLARATIONS || budget.left < 200 {
            break;
        }
        if skip_names.contains(&id.as_str()) {
            continue;
        }
        let hits: Vec<SymbolHit> = source
            .symbols_named(&id)
            .into_iter()
            .filter(|h| (engine || !h.engine) && is_callable_or_type(h.symbol.kind))
            .filter(|h| Some(h.file.as_str()) != skip_file)
            .collect();
        // The project's first, a header first (the declaration), then a
        // definition.
        let best = hits.iter().min_by_key(|h| {
            (
                h.engine,
                !is_header(&h.file),
                !h.symbol.is_definition,
                h.symbol.line,
            )
        });
        let Some(hit) = best else { continue };
        if !shown.insert((hit.file.clone(), hit.symbol.line)) {
            continue;
        }
        let Some(file_text) = source.read(&hit.file) else {
            continue;
        };
        let last = hit
            .symbol
            .end_line
            .min(hit.symbol.line + DECLARATION_LINES - 1);
        let code = numbered(&file_text, hit.symbol.line, last);
        let part = format!("// {}\n{code}", hit.file);
        let kept = budget.take(&part, usize::MAX);
        if kept.is_empty() {
            break;
        }
        parts.push(kept);
    }
    parts.join("\n\n")
}

#[cfg(test)]
#[path = "context_tests.rs"]
mod tests;

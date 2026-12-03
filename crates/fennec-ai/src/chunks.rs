//! What semantic search embeds (spec, "What is embedded"): one chunk per
//! symbol of the index that has a body or a leading comment, and windows of
//! lines for non-code text files. Prompts of the embedding model (ticket 01).

use fennec_index::{Symbol, SymbolKind};

/// Longest chunk text, in characters. The server refuses an input longer
/// than its physical batch (2,048 tokens). On Powerz the 40 longest chunks
/// run at 3.1 characters per token or more (971 tokens at most), but ticket
/// 01 met an input at 1.44 (2,000 characters, 1,386 tokens): 2,800
/// characters stay under 2,048 tokens even then.
pub const MAX_CHUNK_CHARS: usize = 2800;
/// Lines per window of a text file, and lines shared by two windows.
pub const WINDOW_LINES: usize = 40;
pub const WINDOW_OVERLAP: usize = 10;
/// Text files larger than this are not embedded (generated data, dumps).
pub const MAX_TEXT_FILE_BYTES: u64 = 512 * 1024;

/// Non-code files cut into windows. Kept in this one place.
pub const TEXT_EXTENSIONS: &[&str] = &["ini", "json", "md", "txt", "uplugin", "uproject"];

/// Whether `path` is a text file embedded by windows.
pub fn is_text_file(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| TEXT_EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

/// `kind` of a window chunk.
pub const WINDOW_KIND: &str = "window";

/// One piece of a file to embed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    /// Relative to the project root, `/`-separated.
    pub file: String,
    /// 1-based, inclusive.
    pub start_line: u32,
    pub end_line: u32,
    /// Qualified name of the symbol, or the file name for a window.
    pub name: String,
    /// `SymbolKind::as_str()`, or [`WINDOW_KIND`].
    pub kind: String,
    /// The text embedded after the prompt (header and code).
    pub text: String,
}

impl Chunk {
    /// The input sent to the model: the document prompt of embeddinggemma.
    pub fn document(&self) -> String {
        document_prompt(&self.text)
    }

    /// Hash of [`Chunk::document`]: a chunk whose input did not change is
    /// not embedded again (a prompt change re-embeds everything).
    pub fn hash(&self) -> i64 {
        fnv1a(self.document().as_bytes()) as i64
    }
}

/// Document prompt of embeddinggemma (ticket 01).
pub fn document_prompt(text: &str) -> String {
    format!("title: none | text: {text}")
}

/// Query prompt of embeddinggemma (ticket 01).
pub fn query_prompt(query: &str) -> String {
    format!("task: code retrieval | query: {query}")
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Kinds whose definitions hold other symbols: their chunk keeps the
/// members' declarations and leaves out bodies that have their own chunk.
fn is_container(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Class
            | SymbolKind::Struct
            | SymbolKind::Union
            | SymbolKind::Interface
            | SymbolKind::Enum
    )
}

/// Whether a symbol gets its own chunk. Fields, enum values, namespaces and
/// bodyless declarations are folded into their class chunk.
fn gets_chunk(s: &Symbol, commented: bool) -> bool {
    if !s.is_definition {
        return false;
    }
    let multi_line = s.end_line > s.line;
    match s.kind {
        SymbolKind::Namespace | SymbolKind::Field | SymbolKind::EnumValue => false,
        k if is_container(k) => true,
        SymbolKind::Function | SymbolKind::Method | SymbolKind::Property | SymbolKind::Macro => {
            multi_line || commented
        }
        SymbolKind::Typedef => commented,
        _ => false,
    }
}

/// A line above a declaration that belongs to it: a comment, an Unreal
/// reflection macro (`UFUNCTION(...)`), a `template` line or a C# attribute.
fn is_preamble(line: &str) -> bool {
    let t = line.trim_start();
    if t.starts_with("//") || t.starts_with("/*") || t.starts_with('*') || t.starts_with("template")
    {
        return true;
    }
    if t.starts_with('[') && t.trim_end().ends_with(']') {
        return true;
    }
    // UFUNCTION(, UPROPERTY(, UCLASS(, USTRUCT(, UENUM(, UINTERFACE(, UMETA(
    let head: String = t
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    head.len() > 1
        && head.starts_with('U')
        && head[1..].chars().all(|c| c.is_ascii_uppercase())
        && t[head.len()..].trim_start().starts_with('(')
}

fn is_comment(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("//") || t.starts_with("/*") || t.starts_with('*')
}

/// First line (1-based) of the preamble above line `line`, and whether it
/// holds a comment.
fn preamble_start(lines: &[&str], line: u32) -> (u32, bool) {
    let mut start = line;
    let mut commented = false;
    while start > 1 {
        let above = lines.get(start as usize - 2).copied().unwrap_or("");
        if above.trim().is_empty() || !is_preamble(above) {
            break;
        }
        commented |= is_comment(above);
        start -= 1;
    }
    (start, commented)
}

/// Chunks of a code file from its index symbols (with their end lines).
pub fn code_chunks(file: &str, source: &str, symbols: &[Symbol]) -> Vec<Chunk> {
    let lines: Vec<&str> = source.lines().collect();
    let last = lines.len() as u32;
    let chosen: Vec<(&Symbol, u32)> = symbols
        .iter()
        .filter(|s| s.line >= 1 && s.line <= last)
        .filter_map(|s| {
            let (start, commented) = preamble_start(&lines, s.line);
            gets_chunk(s, commented).then_some((s, start))
        })
        .collect();
    chosen
        .iter()
        .map(|&(s, start)| {
            let end = s.end_line.clamp(s.line, last);
            // Bodies inside this range that have their own chunk: only
            // their first line stays here.
            let inner: Vec<(u32, u32)> = if is_container(s.kind) {
                chosen
                    .iter()
                    .filter(|(o, _)| !std::ptr::eq(*o, s) && o.line > s.line && o.end_line <= end)
                    .map(|(o, _)| (o.line, o.end_line))
                    .collect()
            } else {
                Vec::new()
            };
            let mut body = String::new();
            let mut n = start;
            while n <= end {
                if let Some(&(from, to)) = inner.iter().find(|(from, _)| *from == n) {
                    push_line(&mut body, lines[n as usize - 1]);
                    if to > from {
                        body.push_str("\t…\n");
                    }
                    n = to.max(from) + 1;
                    continue;
                }
                push_line(&mut body, lines[n as usize - 1]);
                n += 1;
            }
            let text = cap(format!(
                "{} {}\n{file}\n{body}",
                s.kind.as_str(),
                s.qualified_name
            ));
            Chunk {
                file: file.to_string(),
                start_line: start,
                end_line: end,
                name: s.qualified_name.clone(),
                kind: s.kind.as_str().to_string(),
                text,
            }
        })
        .collect()
}

fn push_line(out: &mut String, line: &str) {
    out.push_str(line.trim_end());
    out.push('\n');
}

/// Cuts `text` to [`MAX_CHUNK_CHARS`] at a line end, marking the cut.
fn cap(mut text: String) -> String {
    while text.ends_with('\n') {
        text.pop();
    }
    if text.chars().count() <= MAX_CHUNK_CHARS {
        return text;
    }
    let cut = text
        .char_indices()
        .nth(MAX_CHUNK_CHARS - 2)
        .map_or(text.len(), |(i, _)| i);
    let at_line = text[..cut]
        .rfind('\n')
        .filter(|&i| i > cut / 2)
        .unwrap_or(cut);
    text.truncate(at_line);
    text.push_str("\n…");
    text
}

/// Windows of [`WINDOW_LINES`] lines, [`WINDOW_OVERLAP`] shared with the
/// next one, of a non-code text file. Blank windows are skipped.
pub fn text_chunks(file: &str, source: &str) -> Vec<Chunk> {
    let lines: Vec<&str> = source.lines().collect();
    let name = file.rsplit('/').next().unwrap_or(file).to_string();
    let step = WINDOW_LINES - WINDOW_OVERLAP;
    let mut out = Vec::new();
    let mut start = 0;
    while start < lines.len() {
        let end = (start + WINDOW_LINES).min(lines.len());
        let window = &lines[start..end];
        if window.iter().any(|l| !l.trim().is_empty()) {
            let mut body = String::new();
            for l in window {
                push_line(&mut body, l);
            }
            out.push(Chunk {
                file: file.to_string(),
                start_line: start as u32 + 1,
                end_line: end as u32,
                name: name.clone(),
                kind: WINDOW_KIND.to_string(),
                text: cap(format!("{file}\n{body}")),
            });
        }
        if end == lines.len() {
            break;
        }
        start += step;
    }
    out
}

#[cfg(test)]
#[path = "chunks_tests.rs"]
mod tests;

//! Local declarations: where a local variable or a parameter used at some
//! position of a file is declared.
//!
//! The index never records locals (they are not worth a database row), so go
//! to definition asks this module first. It parses the one file with
//! tree-sitter, finds the declarations of the name that are in scope at the
//! position and returns the closest one. Like the rest of the index it
//! approximates: no overloads, no type information, no preprocessor.

use crate::mask::mask;
use std::cell::RefCell;
use tree_sitter::{Language, Node, Parser};

/// Where a local is declared: the name's 1-based line and 0-based column in
/// characters (what the viewer counts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDeclaration {
    pub line: u32,
    pub column: u32,
}

thread_local! {
    static CPP: RefCell<Option<Parser>> = const { RefCell::new(None) };
    static CSHARP: RefCell<Option<Parser>> = const { RefCell::new(None) };
}

fn parse(
    cell: &'static std::thread::LocalKey<RefCell<Option<Parser>>>,
    language: Language,
    text: &str,
) -> Option<tree_sitter::Tree> {
    cell.with(|p| {
        let mut p = p.borrow_mut();
        let parser = p.get_or_insert_with(|| {
            let mut parser = Parser::new();
            parser
                .set_language(&language)
                .expect("the grammar matches the tree-sitter version");
            parser
        });
        parser.parse(text, None)
    })
}

/// The declaration of the local variable or parameter `name` that the use at
/// (`line`, `column`) refers to, `None` when it is not one (a member, a type,
/// a name reached through `.`, `->` or `::`, an unparsable place...).
/// `line` is 1-based, `column` counts characters from 0 and may be on either
/// side of the name's characters.
pub fn local_declaration(
    source: &str,
    csharp: bool,
    name: &str,
    line: u32,
    column: u32,
    extra_macros: &[String],
) -> Option<LocalDeclaration> {
    let text = if csharp {
        // Same length as the byte order mark Visual Studio writes.
        match source.strip_prefix('\u{feff}') {
            Some(rest) => format!("   {rest}"),
            None => source.to_owned(),
        }
    } else {
        mask(source, extra_macros)
    };
    let at = byte_offset(&text, line, column)?;
    let tree = if csharp {
        parse(&CSHARP, tree_sitter_c_sharp::LANGUAGE.into(), &text)?
    } else {
        parse(&CPP, tree_sitter_cpp::LANGUAGE.into(), &text)?
    };
    let src = text.as_bytes();
    let root = tree.root_node();

    let used = identifier_at(root, src, name, at)?;
    if is_member_access(src, used.start_byte()) {
        return None;
    }

    let mut found = Vec::new();
    collect(root, src, csharp, name, &mut found);
    // The closest declaration made before the use, whose scope holds it.
    let best = found
        .into_iter()
        .filter(|d| {
            d.name.end_byte() <= used.start_byte()
                && d.scope.start_byte() <= used.start_byte()
                && used.end_byte() <= d.scope.end_byte()
        })
        .max_by_key(|d| d.name.start_byte())?;
    // The use is the declaration itself (go to the index instead).
    if best.name.id() == used.id() {
        return None;
    }
    let p = best.name.start_position();
    let line_text = text.lines().nth(p.row).unwrap_or("");
    let column = line_text
        .get(..p.column)
        .map_or(p.column, |s| s.chars().count());
    Some(LocalDeclaration {
        line: p.row as u32 + 1,
        column: column as u32,
    })
}

/// Byte offset of (`line` from 1, `column` in characters from 0).
fn byte_offset(text: &str, line: u32, column: u32) -> Option<usize> {
    let mut start = 0;
    for _ in 1..line {
        start += text[start..].find('\n')? + 1;
    }
    let rest = &text[start..];
    let line_end = rest.find('\n').unwrap_or(rest.len());
    let row = &rest[..line_end];
    let within = row
        .char_indices()
        .nth(column as usize)
        .map_or(row.len(), |(i, _)| i);
    Some(start + within)
}

/// The identifier named `name` the position `at` is on or right after.
fn identifier_at<'t>(root: Node<'t>, src: &[u8], name: &str, at: usize) -> Option<Node<'t>> {
    let candidates = [at, at.saturating_sub(1)];
    candidates.into_iter().find_map(|b| {
        let n = root.descendant_for_byte_range(b, b + 1)?;
        (n.child_count() == 0 && &src[n.byte_range()] == name.as_bytes()).then_some(n)
    })
}

/// `a.name`, `a->name`, `A::name`: the name is not looked up in the blocks.
fn is_member_access(src: &[u8], start: usize) -> bool {
    let before = &src[..start];
    let end = before
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(0, |i| i + 1);
    let before = &before[..end];
    before.ends_with(b".") || before.ends_with(b"->") || before.ends_with(b"::")
}

struct Declared<'t> {
    /// The identifier that names the variable.
    name: Node<'t>,
    /// Where it is visible.
    scope: Node<'t>,
}

/// C++ declarators that wrap the one that names the variable.
const CPP_WRAPPERS: &[&str] = &[
    "pointer_declarator",
    "reference_declarator",
    "parenthesized_declarator",
    "array_declarator",
    "init_declarator",
    "attributed_declarator",
];

/// Where a C++ local lives; the first of these above it is its scope.
const CPP_BLOCKS: &[&str] = &[
    "compound_statement",
    "for_statement",
    "for_range_loop",
    "if_statement",
    "while_statement",
    "switch_statement",
    "catch_clause",
    "lambda_expression",
    "function_definition",
];

const CSHARP_BLOCKS: &[&str] = &[
    "block",
    "for_statement",
    "foreach_statement",
    "using_statement",
    "fixed_statement",
    "catch_clause",
    "switch_section",
    "lambda_expression",
    "anonymous_method_expression",
    "local_function_statement",
    "method_declaration",
    "constructor_declaration",
    "destructor_declaration",
    "operator_declaration",
    "conversion_operator_declaration",
    "indexer_declaration",
    "accessor_declaration",
    "arrow_expression_clause",
    "delegate_declaration",
    "class_declaration",
    "struct_declaration",
    "record_declaration",
    "record_struct_declaration",
    "interface_declaration",
];

fn ancestor_of<'t>(n: Node<'t>, kinds: &[&str]) -> Option<Node<'t>> {
    let mut p = n.parent();
    while let Some(a) = p {
        if kinds.contains(&a.kind()) {
            return Some(a);
        }
        p = a.parent();
    }
    None
}

fn collect<'t>(n: Node<'t>, src: &[u8], csharp: bool, name: &str, out: &mut Vec<Declared<'t>>) {
    if csharp {
        csharp_declared(n, src, name, out);
    } else {
        cpp_declared(n, src, name, out);
    }
    let mut cursor = n.walk();
    for child in n.children(&mut cursor) {
        collect(child, src, csharp, name, out);
    }
}

fn named<'t>(n: Node<'t>, src: &[u8], name: &str) -> Option<Node<'t>> {
    (n.kind() == "identifier" && &src[n.byte_range()] == name.as_bytes()).then_some(n)
}

// ------------------------------------------------------------------- C++

/// The identifier a (possibly wrapped) C++ declarator names.
fn cpp_declarator_name<'t>(mut d: Node<'t>) -> Option<Node<'t>> {
    loop {
        if d.kind() == "identifier" {
            return Some(d);
        }
        if !CPP_WRAPPERS.contains(&d.kind()) {
            return None;
        }
        d = d
            .child_by_field_name("declarator")
            .or_else(|| d.named_child(0))?;
    }
}

fn cpp_declared<'t>(n: Node<'t>, src: &[u8], name: &str, out: &mut Vec<Declared<'t>>) {
    match n.kind() {
        // A parameter belongs to the function, lambda or `catch` it is in.
        "parameter_declaration"
        | "optional_parameter_declaration"
        | "variadic_parameter_declaration" => {
            let scope = ancestor_of(
                n,
                &["function_definition", "lambda_expression", "catch_clause"],
            );
            let id = n
                .child_by_field_name("declarator")
                .and_then(cpp_declarator_name)
                .and_then(|d| named(d, src, name));
            if let (Some(scope), Some(name)) = (scope, id) {
                out.push(Declared { name, scope });
            }
        }
        // `T a, *b = 0;` in a function body, or in a `for` / `if` head.
        "declaration" => {
            if ancestor_of(n, &["function_definition"]).is_none() {
                return;
            }
            let Some(scope) = ancestor_of(n, CPP_BLOCKS) else {
                return;
            };
            let mut cursor = n.walk();
            for d in n.children_by_field_name("declarator", &mut cursor) {
                if let Some(id) = cpp_declarator_name(d).and_then(|d| named(d, src, name)) {
                    out.push(Declared { name: id, scope });
                }
            }
        }
        // `for (auto& x : xs)`.
        "for_range_loop" => {
            let id = n
                .child_by_field_name("declarator")
                .and_then(cpp_declarator_name)
                .and_then(|d| named(d, src, name));
            if let Some(name) = id {
                out.push(Declared { name, scope: n });
            }
        }
        _ => {}
    }
}

// -------------------------------------------------------------------- C#

fn csharp_declared<'t>(n: Node<'t>, src: &[u8], name: &str, out: &mut Vec<Declared<'t>>) {
    let first_identifier = |n: Node<'t>| {
        n.child_by_field_name("name")
            .or_else(|| {
                let mut cursor = n.walk();
                n.children(&mut cursor).find(|c| c.kind() == "identifier")
            })
            .and_then(|i| named(i, src, name))
    };
    match n.kind() {
        // `int a = 1, b;` (not a field: those are indexed).
        "variable_declarator" => {
            let in_field = n.parent().and_then(|p| p.parent()).is_some_and(|g| {
                matches!(g.kind(), "field_declaration" | "event_field_declaration")
            });
            if in_field {
                return;
            }
            if let (Some(scope), Some(id)) = (ancestor_of(n, CSHARP_BLOCKS), first_identifier(n)) {
                out.push(Declared { name: id, scope });
            }
        }
        // Method, constructor, lambda... parameter (and the parameters of a primary constructor).
        "parameter" => {
            if let (Some(scope), Some(id)) = (ancestor_of(n, CSHARP_BLOCKS), first_identifier(n)) {
                out.push(Declared { name: id, scope });
            }
        }
        // `catch (E e)`, `out var x`, `o is Foo f`.
        "catch_declaration" | "declaration_expression" | "declaration_pattern" => {
            if let (Some(scope), Some(id)) = (ancestor_of(n, CSHARP_BLOCKS), first_identifier(n)) {
                out.push(Declared { name: id, scope });
            }
        }
        // `foreach (var x in xs)`.
        "foreach_statement" => {
            let id = n
                .child_by_field_name("left")
                .or_else(|| n.child_by_field_name("name"))
                .and_then(|i| named(i, src, name));
            if let Some(name) = id {
                out.push(Declared { name, scope: n });
            }
        }
        // `x => ...`: the parameter is a bare identifier.
        "lambda_expression" => {
            let id = n.child_by_field_name("parameters").filter(|p| {
                p.kind() == "implicit_parameter" && &src[p.byte_range()] == name.as_bytes()
            });
            if let Some(name) = id {
                out.push(Declared { name, scope: n });
            }
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "locals_tests.rs"]
mod tests;

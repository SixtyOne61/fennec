//! C# symbol extraction with tree-sitter (phase 2c).
//!
//! [`parse_csharp`] parses a file and walks the syntax tree for the symbols
//! the index records: namespaces, types, members. Like the C++ side it never
//! resolves a name. Scopes are joined with `.` (`N.Foo.Bar`), the way C# is
//! written; there are no includes (`using` is not a file reference).

use crate::symbols::{FileSymbols, Symbol, SymbolKind, declaration_end};
use std::cell::RefCell;
use tree_sitter::{Node, Parser};

thread_local! {
    static PARSER: RefCell<Option<Parser>> = const { RefCell::new(None) };
}

/// Symbols of one C# file. A syntax error loses only what is around it.
pub fn parse_csharp(source: &str) -> FileSymbols {
    // Visual Studio writes a byte order mark; blank it out (same length, so
    // columns on the first line stay what the file says).
    let blanked;
    let source = if let Some(rest) = source.strip_prefix('\u{feff}') {
        blanked = format!("   {rest}");
        blanked.as_str()
    } else {
        source
    };
    let tree = PARSER.with(|p| {
        let mut p = p.borrow_mut();
        let parser = p.get_or_insert_with(|| {
            let mut parser = Parser::new();
            parser
                .set_language(&tree_sitter_c_sharp::LANGUAGE.into())
                .expect("tree-sitter-c-sharp matches the tree-sitter version");
            parser
        });
        parser.parse(source, None)
    });
    let Some(tree) = tree else {
        return FileSymbols::default();
    };
    let mut x = Extractor {
        src: source.as_bytes(),
        out: FileSymbols::default(),
        scope: Vec::new(),
    };
    x.visit(tree.root_node());
    x.out
}

struct Scope {
    /// Full path: `N.Foo`.
    path: String,
    is_interface: bool,
}

struct Extractor<'a> {
    src: &'a [u8],
    out: FileSymbols,
    scope: Vec<Scope>,
}

impl Extractor<'_> {
    fn text(&self, n: Node) -> String {
        String::from_utf8_lossy(&self.src[n.byte_range()]).into_owned()
    }

    fn visit(&mut self, n: Node) {
        match n.kind() {
            "namespace_declaration" => self.namespace(n),
            // Its members are the siblings that follow, until the end of the
            // file: the scope is never popped.
            "file_scoped_namespace_declaration" => {
                if let Some(path) = self.declare_namespace(n) {
                    self.scope.push(Scope {
                        path,
                        is_interface: false,
                    });
                }
            }
            "class_declaration" | "record_declaration" | "record_struct_declaration" => {
                self.type_declaration(n, SymbolKind::Class);
            }
            "struct_declaration" => self.type_declaration(n, SymbolKind::Struct),
            "interface_declaration" => self.type_declaration(n, SymbolKind::Interface),
            "enum_declaration" => self.enumeration(n),
            "delegate_declaration" => self.member(n, SymbolKind::Typedef, true),
            "method_declaration" => {
                let defined = n.child_by_field_name("body").is_some();
                self.member(n, SymbolKind::Method, defined);
            }
            "constructor_declaration" => self.member(n, SymbolKind::Method, true),
            "destructor_declaration" => {
                if let Some(name) = n.child_by_field_name("name") {
                    let text = format!("~{}", self.text(name));
                    self.push(name, &text, SymbolKind::Method, true);
                }
            }
            "property_declaration" => {
                let defined = self.is_defined_member(n);
                self.member(n, SymbolKind::Property, defined);
            }
            "indexer_declaration" => {
                let defined = self.is_defined_member(n);
                self.push(n, "this", SymbolKind::Property, defined);
            }
            "event_declaration" => self.member(n, SymbolKind::Field, true),
            "field_declaration" | "event_field_declaration" => self.fields(n),
            // Error recovery and conditional compilation wrap declarations.
            "compilation_unit" | "declaration_list" | "ERROR" => self.visit_children(n),
            k if k.starts_with("preproc_") => self.visit_children(n),
            // Statements, expressions and bodies hold locals only.
            _ => {}
        }
    }

    fn visit_children(&mut self, n: Node) {
        let mut c = n.walk();
        for child in n.named_children(&mut c) {
            self.visit(child);
        }
    }

    /// Not an interface member and not `abstract`: those are declarations.
    fn is_defined_member(&self, n: Node) -> bool {
        if self.scope.last().is_some_and(|s| s.is_interface) {
            return false;
        }
        let mut c = n.walk();
        !n.children(&mut c)
            .any(|m| m.kind() == "modifier" && self.text(m) == "abstract")
    }

    /// Records the namespace `n` declares, returning its full path.
    fn declare_namespace(&mut self, n: Node) -> Option<String> {
        let name = n.child_by_field_name("name")?;
        let written = self.text(name).replace(char::is_whitespace, "");
        // `namespace A.B` declares `B` inside `A`.
        let (qualifier, last) = match written.rsplit_once('.') {
            Some((q, l)) => (q, l),
            None => ("", written.as_str()),
        };
        let container = join(&self.scope_path(), qualifier);
        let pos = name.start_position();
        self.out.symbols.push(Symbol {
            name: last.to_string(),
            qualified_name: join(&container, last),
            kind: SymbolKind::Namespace,
            container,
            line: pos.row as u32 + 1,
            column: pos.column as u32,
            is_definition: true,
            end_line: declaration_end(name, CSHARP_LISTS),
        });
        Some(join(&self.scope_path(), &written))
    }

    fn namespace(&mut self, n: Node) {
        let Some(path) = self.declare_namespace(n) else {
            return;
        };
        if let Some(body) = n.child_by_field_name("body") {
            self.scoped(path, false, |x| x.visit_children(body));
        }
    }

    fn type_declaration(&mut self, n: Node, kind: SymbolKind) {
        let Some(name) = n.child_by_field_name("name") else {
            return;
        };
        let text = self.text(name);
        self.push(name, &text, kind, true);
        if let Some(body) = n.child_by_field_name("body") {
            let path = join(&self.scope_path(), &text);
            self.scoped(path, kind == SymbolKind::Interface, |x| {
                x.visit_children(body);
            });
        }
    }

    fn enumeration(&mut self, n: Node) {
        let Some(name) = n.child_by_field_name("name") else {
            return;
        };
        let text = self.text(name);
        self.push(name, &text, SymbolKind::Enum, true);
        let Some(body) = n.child_by_field_name("body") else {
            return;
        };
        let path = join(&self.scope_path(), &text);
        self.scoped(path, false, |x| {
            let mut c = body.walk();
            for member in body.named_children(&mut c) {
                if member.kind() == "enum_member_declaration"
                    && let Some(m) = member.child_by_field_name("name")
                {
                    let text = x.text(m);
                    x.push(m, &text, SymbolKind::EnumValue, true);
                }
            }
        });
    }

    /// A member with a `name` field.
    fn member(&mut self, n: Node, kind: SymbolKind, is_definition: bool) {
        if let Some(name) = n.child_by_field_name("name") {
            let text = self.text(name);
            self.push(name, &text, kind, is_definition);
        }
    }

    /// `int a, b;` and `event Action Changed;`: one field per declarator.
    fn fields(&mut self, n: Node) {
        let mut c = n.walk();
        let Some(decl) = n
            .named_children(&mut c)
            .find(|k| k.kind() == "variable_declaration")
        else {
            return;
        };
        let mut c = decl.walk();
        for d in decl.named_children(&mut c) {
            if d.kind() == "variable_declarator"
                && let Some(name) = d.child_by_field_name("name")
            {
                let text = self.text(name);
                self.push(name, &text, SymbolKind::Field, true);
            }
        }
    }

    fn scoped(&mut self, path: String, is_interface: bool, f: impl FnOnce(&mut Self)) {
        self.scope.push(Scope { path, is_interface });
        f(self);
        self.scope.pop();
    }

    fn scope_path(&self) -> String {
        self.scope
            .last()
            .map(|s| s.path.clone())
            .unwrap_or_default()
    }

    fn push(&mut self, at: Node, name: &str, kind: SymbolKind, is_definition: bool) {
        if name.is_empty() {
            return;
        }
        let container = self.scope_path();
        let pos = at.start_position();
        self.out.symbols.push(Symbol {
            name: name.to_string(),
            qualified_name: join(&container, name),
            kind,
            container,
            line: pos.row as u32 + 1,
            column: pos.column as u32,
            is_definition,
            end_line: declaration_end(at, CSHARP_LISTS),
        });
    }
}

/// C# nodes that list declarations: a declaration ends below them.
const CSHARP_LISTS: &[&str] = &[
    "compilation_unit",
    "declaration_list",
    "enum_member_declaration_list",
    "file_scoped_namespace_declaration",
    "block",
    "ERROR",
];

fn join(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_string(),
        (_, true) => a.to_string(),
        _ => format!("{a}.{b}"),
    }
}

#[cfg(test)]
#[path = "csharp_tests.rs"]
mod tests;

//! C++ symbol extraction with tree-sitter (ADR-0005).
//!
//! [`parse_cpp`] masks the Unreal macros ([`crate::mask`]), parses the file
//! and walks the syntax tree for the symbols the index records. It never
//! runs the preprocessor and never resolves a name: a symbol is what the
//! file declares, with the scope it is written in.

use crate::mask::mask;
use std::cell::RefCell;
use tree_sitter::{Node, Parser};

/// Serialized (to the window) as [`SymbolKind::as_str`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SymbolKind {
    Class,
    Struct,
    Union,
    Enum,
    EnumValue,
    Namespace,
    Function,
    Method,
    Field,
    /// C# `interface`.
    Interface,
    /// C# property or indexer.
    Property,
    /// `typedef`, `using X = ...`, C# `delegate` and types declared by an Unreal `DECLARE_*` macro.
    Typedef,
    /// `#define`.
    Macro,
}

impl SymbolKind {
    /// Stable name, stored in the database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Class => "class",
            Self::Struct => "struct",
            Self::Union => "union",
            Self::Enum => "enum",
            Self::EnumValue => "enum_value",
            Self::Namespace => "namespace",
            Self::Function => "function",
            Self::Method => "method",
            Self::Field => "field",
            Self::Interface => "interface",
            Self::Property => "property",
            Self::Typedef => "typedef",
            Self::Macro => "macro",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "class" => Self::Class,
            "struct" => Self::Struct,
            "union" => Self::Union,
            "enum" => Self::Enum,
            "enum_value" => Self::EnumValue,
            "namespace" => Self::Namespace,
            "function" => Self::Function,
            "method" => Self::Method,
            "field" => Self::Field,
            "interface" => Self::Interface,
            "property" => Self::Property,
            "typedef" => Self::Typedef,
            "macro" => Self::Macro,
            _ => return None,
        })
    }

    /// Classes, structs, unions and enums: what a type name resolves to.
    pub fn is_type(self) -> bool {
        matches!(
            self,
            Self::Class | Self::Struct | Self::Union | Self::Enum | Self::Interface | Self::Typedef
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    /// Last segment: `Bar` for `AFoo::Bar`.
    pub name: String,
    /// With the scope it is written in: `N::AFoo::Bar`.
    pub qualified_name: String,
    pub kind: SymbolKind,
    /// Enclosing scope (`N::AFoo`), empty at file level.
    pub container: String,
    /// 1-based line of the name.
    pub line: u32,
    /// 0-based byte column of the name.
    pub column: u32,
    /// `false` for a declaration without a body (`void F();`).
    pub is_definition: bool,
    /// 1-based last line of the whole declaration: the end of the body for a
    /// definition (`template` included), of the statement otherwise.
    pub end_line: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Include {
    /// As written: `A/B.h`.
    pub path: String,
    pub line: u32,
    /// `<...>` rather than `"..."`.
    pub system: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileSymbols {
    pub symbols: Vec<Symbol>,
    pub includes: Vec<Include>,
}

thread_local! {
    static PARSER: RefCell<Option<Parser>> = const { RefCell::new(None) };
}

/// Symbols and includes of one C++ file. `extra_macros` are masked besides
/// the built-in Unreal ones (see [`mask`]). A syntax error loses only what
/// is around it.
pub fn parse_cpp(source: &str, extra_macros: &[String]) -> FileSymbols {
    let masked = mask(source, extra_macros);
    let tree = PARSER.with(|p| {
        let mut p = p.borrow_mut();
        let parser = p.get_or_insert_with(|| {
            let mut parser = Parser::new();
            parser
                .set_language(&tree_sitter_cpp::LANGUAGE.into())
                .expect("tree-sitter-cpp matches the tree-sitter version");
            parser
        });
        parser.parse(&masked, None)
    });
    let Some(tree) = tree else {
        return FileSymbols::default();
    };
    let mut x = Extractor {
        src: masked.as_bytes(),
        out: FileSymbols::default(),
        scope: Vec::new(),
    };
    x.visit(tree.root_node());
    x.out
}

struct Scope {
    name: String,
    is_class: bool,
}

struct Extractor<'a> {
    src: &'a [u8],
    out: FileSymbols,
    scope: Vec<Scope>,
}

/// Declarator kinds that wrap the real declarator (`*p`, `&r`, `(f)`, `a[3]`).
const WRAPPERS: &[&str] = &[
    "pointer_declarator",
    "reference_declarator",
    "parenthesized_declarator",
    "array_declarator",
    "init_declarator",
    "attributed_declarator",
];

const NAMES: &[&str] = &[
    "identifier",
    "field_identifier",
    "type_identifier",
    "namespace_identifier",
    "destructor_name",
    "operator_name",
    "operator_cast",
    "template_type",
    "template_function",
    "template_method",
];

impl Extractor<'_> {
    fn text(&self, n: Node) -> String {
        String::from_utf8_lossy(&self.src[n.byte_range()]).into_owned()
    }

    fn visit(&mut self, n: Node) {
        match n.kind() {
            "preproc_include" => self.include(n),
            "preproc_def" | "preproc_function_def" => {
                if let Some(name) = n.child_by_field_name("name") {
                    self.push(name, "", &self.text(name), SymbolKind::Macro, true);
                }
            }
            "namespace_definition" => self.namespace(n),
            "class_specifier" => self.class(n, SymbolKind::Class),
            "struct_specifier" => self.class(n, SymbolKind::Struct),
            "union_specifier" => self.class(n, SymbolKind::Union),
            "enum_specifier" => self.enumeration(n),
            "function_definition" => self.function_definition(n),
            "declaration" | "field_declaration" => self.declaration(n),
            "alias_declaration" => {
                if let Some(name) = n.child_by_field_name("name") {
                    self.push(name, "", &self.text(name), SymbolKind::Typedef, true);
                }
            }
            "type_definition" => self.type_definition(n),
            // `DECLARE_LOG_CATEGORY_EXTERN(LogX, Log, All);`
            "expression_statement" => {
                let mut c = n.walk();
                if let Some(call) = n
                    .named_children(&mut c)
                    .find(|k| k.kind() == "call_expression")
                    && let Some(f) = call.child_by_field_name("function")
                    && is_declare_macro(&self.text(f))
                    && let Some(arg) = call
                        .child_by_field_name("arguments")
                        .and_then(|a| a.named_child(0))
                    && arg.kind() == "identifier"
                {
                    self.push(arg, "", &self.text(arg), SymbolKind::Typedef, true);
                }
            }
            // A macro call whose arguments are types (`DECLARE_DELEGATE(FOnX, float)`)
            // does not parse as a call: the grammar gives an error around a declarator.
            "ERROR" => {
                let mut c = n.walk();
                for child in n.named_children(&mut c) {
                    if child.kind() == "function_declarator" {
                        if let Some(arg) = self.declared_by_macro(child) {
                            self.push(arg, "", &self.text(arg), SymbolKind::Typedef, true);
                        }
                    } else {
                        self.visit(child);
                    }
                }
            }
            // Function bodies hold locals only.
            "compound_statement" => {}
            _ => self.visit_children(n),
        }
    }

    fn visit_children(&mut self, n: Node) {
        let mut c = n.walk();
        for child in n.named_children(&mut c) {
            self.visit(child);
        }
    }

    fn include(&mut self, n: Node) {
        let Some(path) = n.child_by_field_name("path") else {
            return;
        };
        let (text, system) = match path.kind() {
            "string_literal" => (self.text(path).trim_matches('"').to_string(), false),
            "system_lib_string" => (self.text(path).trim_matches(['<', '>']).to_string(), true),
            // `#include MACRO`: nothing to resolve.
            _ => return,
        };
        self.out.includes.push(Include {
            path: text,
            line: line(n),
            system,
        });
    }

    fn namespace(&mut self, n: Node) {
        let Some(body) = n.child_by_field_name("body") else {
            return;
        };
        let Some(name) = n.child_by_field_name("name") else {
            // Anonymous namespace: its members belong to the enclosing scope.
            self.visit_children(body);
            return;
        };
        let full = self.text(name);
        let (qualifier, last) = match full.rsplit_once("::") {
            Some((q, l)) => (q.to_string(), l.to_string()),
            None => (String::new(), full.clone()),
        };
        self.push(name, &qualifier, &last, SymbolKind::Namespace, true);
        self.scoped(&full, false, |x| x.visit_children(body));
    }

    fn class(&mut self, n: Node, kind: SymbolKind) {
        // `class A;` and `struct B* p;` name a type without declaring it.
        let (Some(name), Some(body)) =
            (n.child_by_field_name("name"), n.child_by_field_name("body"))
        else {
            return;
        };
        let (qualifier, last) = self.qualified(name);
        self.push(name, &qualifier, &last, kind, true);
        let full = join(&qualifier, &last);
        self.scoped(&full, true, |x| x.visit_children(body));
    }

    fn enumeration(&mut self, n: Node) {
        let Some(body) = n.child_by_field_name("body") else {
            return;
        };
        let named = n.child_by_field_name("name");
        let mut pushed = None;
        if let Some(name) = named {
            let (qualifier, last) = self.qualified(name);
            self.push(name, &qualifier, &last, SymbolKind::Enum, true);
            pushed = Some(join(&qualifier, &last));
        }
        let walk = |x: &mut Self| {
            let mut c = body.walk();
            for e in body.named_children(&mut c) {
                if e.kind() == "enumerator"
                    && let Some(name) = e.child_by_field_name("name")
                {
                    x.push(name, "", &x.text(name), SymbolKind::EnumValue, true);
                }
            }
        };
        match pushed {
            Some(full) => self.scoped(&full, false, walk),
            None => walk(self),
        }
    }

    fn type_definition(&mut self, n: Node) {
        let mut c = n.walk();
        for d in n.children_by_field_name("declarator", &mut c) {
            if let Some(name) = self.declarator_name(d) {
                self.push(name, "", &self.text(name), SymbolKind::Typedef, true);
            }
        }
        // `typedef struct { ... } Name;`
        self.visit_specifiers(n);
    }

    fn function_definition(&mut self, n: Node) {
        if let Some(d) = n.child_by_field_name("declarator") {
            self.function(d, true);
        }
        self.visit_specifiers(n);
    }

    /// `declaration` (constructors, free functions) and `field_declaration`
    /// (members): functions are recorded as declarations, members as fields.
    /// Variables at file level are not indexed.
    fn declaration(&mut self, n: Node) {
        let in_class = self.scope.last().is_some_and(|s| s.is_class);
        let has_type = n.child_by_field_name("type").is_some();
        let mut c = n.walk();
        for d in n.children_by_field_name("declarator", &mut c) {
            if self.function(d, false) {
                continue;
            }
            if let Some(declared) = self.macro_invocation(d, has_type) {
                // `DECLARE_DELEGATE(FOnX, ...)` declares the type `FOnX`.
                if let Some(name) = declared {
                    self.push(name, "", &self.text(name), SymbolKind::Typedef, true);
                }
                continue;
            }
            // `CB_ATTRIBUTE_ACCESSORS(Health)` reads as a member `Health` of
            // type `CB_ATTRIBUTE_ACCESSORS`: nobody declares `T (name);`.
            if d.kind() == "parenthesized_declarator" {
                continue;
            }
            if in_class
                && n.kind() == "field_declaration"
                && let Some(name) = self.declarator_name(d)
            {
                self.push(name, "", &self.text(name), SymbolKind::Field, true);
            }
        }
        self.visit_specifiers(n);
    }

    /// Visits the class, struct, union and enum definitions inside a
    /// declaration (`struct S {...} s;`, `typedef enum {...} E;`, members).
    fn visit_specifiers(&mut self, n: Node) {
        let mut c = n.walk();
        for child in n.named_children(&mut c) {
            if matches!(
                child.kind(),
                "class_specifier" | "struct_specifier" | "union_specifier" | "enum_specifier"
            ) {
                self.visit(child);
            }
        }
    }

    /// Records the function `d` declares, if it is one. Returns whether it was.
    fn function(&mut self, d: Node, is_definition: bool) -> bool {
        let Some(fd) = self.function_declarator(d) else {
            return false;
        };
        let Some(name_node) = fd.child_by_field_name("declarator") else {
            return false;
        };
        if !self.is_name(name_node) {
            // A function pointer member: `void (*Callback)(int);`.
            return false;
        }
        let (qualifier, name) = self.qualified(name_node);
        if !is_definition && qualifier.is_empty() && self.looks_like_macro(&name) {
            return false;
        }
        let in_class = self.scope.last().is_some_and(|s| s.is_class);
        let kind = if in_class || !qualifier.is_empty() {
            SymbolKind::Method
        } else {
            SymbolKind::Function
        };
        self.push(name_node, &qualifier, &name, kind, is_definition);
        true
    }

    /// Whether a function-looking declaration is a macro invocation such as
    /// `DECLARE_DELEGATE(FOnX)`: no return type, all-caps name, not the
    /// constructor of the enclosing class. Returns the type the macro
    /// declares, if it declares one (`DECLARE_*`).
    fn macro_invocation<'t>(&self, d: Node<'t>, has_type: bool) -> Option<Option<Node<'t>>> {
        if has_type {
            return None;
        }
        let fd = self.function_declarator(d)?;
        let name = self.text(fd.child_by_field_name("declarator")?);
        if !self.looks_like_macro(&name) {
            return None;
        }
        Some(self.declared_by_macro(fd))
    }

    /// The first argument of a `DECLARE_*` macro written as a function
    /// declarator: the name of the type or object it declares.
    fn declared_by_macro<'t>(&self, fd: Node<'t>) -> Option<Node<'t>> {
        let name = self.text(fd.child_by_field_name("declarator")?);
        if !is_declare_macro(&name) {
            return None;
        }
        let first = fd.child_by_field_name("parameters")?.named_child(0)?;
        first
            .child_by_field_name("declarator")
            .and_then(|d| self.declarator_name(d))
            .or_else(|| first.child_by_field_name("type"))
            .filter(|n| matches!(n.kind(), "type_identifier" | "identifier"))
    }

    fn looks_like_macro(&self, name: &str) -> bool {
        let constructor = self
            .scope
            .last()
            .is_some_and(|s| s.is_class && s.name.rsplit("::").next().is_some_and(|n| n == name));
        !constructor
            && name.len() >= 3
            && name.contains('_')
            && name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    }

    /// The `function_declarator` under pointer / reference wrappers.
    fn function_declarator<'t>(&self, mut d: Node<'t>) -> Option<Node<'t>> {
        for _ in 0..8 {
            if d.kind() == "function_declarator" {
                return Some(d);
            }
            if !WRAPPERS.contains(&d.kind()) {
                return None;
            }
            d = inner(d)?;
        }
        None
    }

    /// The identifier a declarator names (`*p[3]` -> `p`).
    fn declarator_name<'t>(&self, mut d: Node<'t>) -> Option<Node<'t>> {
        for _ in 0..8 {
            if matches!(
                d.kind(),
                "identifier" | "field_identifier" | "type_identifier"
            ) {
                return Some(d);
            }
            if d.kind() == "function_declarator" || WRAPPERS.contains(&d.kind()) {
                d = inner(d)?;
            } else {
                return None;
            }
        }
        None
    }

    fn is_name(&self, n: Node) -> bool {
        NAMES.contains(&n.kind()) || n.kind() == "qualified_identifier"
    }

    /// `(qualifier, name)` of a possibly qualified name, without template
    /// arguments: `TBox<T>::Get` -> `("TBox", "Get")`.
    fn qualified(&self, n: Node) -> (String, String) {
        if n.kind() == "qualified_identifier" {
            let scope = n
                .child_by_field_name("scope")
                .map(|s| strip_generics(&self.text(s)))
                .unwrap_or_default();
            let Some(inner) = n.child_by_field_name("name") else {
                return (scope, String::new());
            };
            let (rest, name) = self.qualified(inner);
            return (join(&scope, &rest), name);
        }
        let name = match n.kind() {
            "template_function" | "template_method" | "template_type" => n
                .child_by_field_name("name")
                .map_or_else(|| strip_generics(&self.text(n)), |x| self.text(x)),
            _ => self.text(n),
        };
        (String::new(), name)
    }

    fn scoped(&mut self, name: &str, is_class: bool, f: impl FnOnce(&mut Self)) {
        self.scope.push(Scope {
            name: join(&self.scope_path(), name),
            is_class,
        });
        f(self);
        self.scope.pop();
    }

    /// Names of the enclosing scopes joined (each scope stores its full path).
    fn scope_path(&self) -> String {
        self.scope
            .last()
            .map(|s| s.name.clone())
            .unwrap_or_default()
    }

    fn push(
        &mut self,
        at: Node,
        qualifier: &str,
        name: &str,
        kind: SymbolKind,
        is_definition: bool,
    ) {
        if name.is_empty() {
            return;
        }
        let qualifier = qualifier.trim_start_matches("::");
        let container = join(&self.scope_path(), qualifier);
        let pos = at.start_position();
        self.out.symbols.push(Symbol {
            name: name.to_string(),
            qualified_name: join(&container, name),
            kind,
            container,
            line: pos.row as u32 + 1,
            column: pos.column as u32,
            is_definition,
            end_line: declaration_end(at, CPP_LISTS),
        });
    }
}

/// C++ nodes that list declarations: a declaration ends below them.
const CPP_LISTS: &[&str] = &[
    "translation_unit",
    "declaration_list",
    "field_declaration_list",
    "enumerator_list",
    "compound_statement",
    "preproc_if",
    "preproc_ifdef",
    "preproc_else",
    "preproc_elif",
    "ERROR",
];

/// Last line (1-based) of the declaration whose name is `at`: climbs to the
/// outermost node below one of `lists` (a body, a file, a namespace).
pub(crate) fn declaration_end(at: Node, lists: &[&str]) -> u32 {
    let mut node = at;
    while let Some(parent) = node.parent() {
        if lists.contains(&parent.kind()) {
            break;
        }
        node = parent;
    }
    let end = node.end_position();
    // A node ending at column 0 ends on the line before (its newline).
    let row = if end.column == 0 && end.row > node.start_position().row {
        end.row - 1
    } else {
        end.row
    };
    row as u32 + 1
}

/// `DECLARE_LOG_CATEGORY_EXTERN`, `DECLARE_DELEGATE_OneParam`,
/// `UE_DECLARE_GAMEPLAY_TAG_EXTERN`...: macros whose first argument is a name.
fn is_declare_macro(name: &str) -> bool {
    name.contains("DECLARE_") && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The declarator wrapped by a pointer, reference, array... declarator.
fn inner(d: Node) -> Option<Node> {
    d.child_by_field_name("declarator").or_else(|| {
        let mut c = d.walk();
        d.named_children(&mut c)
            .filter(|n| {
                !matches!(
                    n.kind(),
                    "type_qualifier" | "ms_pointer_modifier" | "comment"
                )
            })
            .last()
    })
}

fn line(n: Node) -> u32 {
    n.start_position().row as u32 + 1
}

fn join(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_string(),
        (_, true) => a.to_string(),
        _ => format!("{a}::{b}"),
    }
}

/// `TBox<int>` -> `TBox`; nested `A<B<C>>::D` -> `A::D`.
fn strip_generics(s: &str) -> String {
    let mut depth = 0usize;
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
#[path = "symbols_tests.rs"]
mod tests;

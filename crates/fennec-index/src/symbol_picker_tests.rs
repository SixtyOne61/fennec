use super::*;
use crate::IndexOptions;
use fennec_files::ProjectFiles;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

fn sym(container: &str, name: &str, kind: SymbolKind, line: u32) -> Symbol {
    Symbol {
        name: name.into(),
        qualified_name: if container.is_empty() {
            name.into()
        } else {
            format!("{container}::{name}")
        },
        kind,
        container: container.into(),
        line,
        column: 0,
        is_definition: true,
        end_line: line,
    }
}

fn labels(o: &[OutlineEntry]) -> Vec<String> {
    o.iter()
        .map(|e| format!("{}{}", "  ".repeat(e.depth as usize), e.label))
        .collect()
}

#[test]
fn an_outline_is_nested_by_the_scopes_of_the_same_file() {
    let o = outline_of(vec![
        sym("", "N", SymbolKind::Namespace, 1),
        sym("N", "AHero", SymbolKind::Class, 2),
        sym("N::AHero", "Jump", SymbolKind::Method, 3),
        sym("N::AHero", "Mode", SymbolKind::Enum, 4),
        sym("N::AHero::Mode", "On", SymbolKind::EnumValue, 4),
        sym("N", "Free", SymbolKind::Function, 9),
    ]);
    assert_eq!(
        labels(&o),
        ["N", "  AHero", "    Jump", "    Mode", "      On", "  Free"]
    );
    assert_eq!(o[2].depth, 2);
}

#[test]
fn out_of_class_definitions_show_their_scope() {
    let o = outline_of(vec![
        sym("AHero", "Jump", SymbolKind::Method, 3),
        sym("AHero", "Hit", SymbolKind::Method, 8),
        sym("", "Helper", SymbolKind::Function, 12),
    ]);
    assert_eq!(labels(&o), ["AHero::Jump", "AHero::Hit", "Helper"]);
    assert!(o.iter().all(|e| e.depth == 0));
}

#[test]
fn a_scope_defined_in_the_file_is_removed_from_the_label_even_when_deeper_ones_are_not() {
    // `N` is in this file, `Outer` (inside it) is not.
    let o = outline_of(vec![
        sym("", "N", SymbolKind::Namespace, 1),
        sym("N::Outer", "Inner", SymbolKind::Method, 3),
    ]);
    assert_eq!(labels(&o), ["N", "  Outer::Inner"]);
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn project() -> (tempfile::TempDir, Index) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Game");
    write(
        &root,
        "Source/Game/Public/Hero.h",
        "#pragma once\nUCLASS()\nclass GAME_API AHero : public AActor\n{\n\tGENERATED_BODY()\npublic:\n\tvoid Jump();\n\tint Health;\n\tenum class EMode { On, Off };\n};\n",
    );
    write(
        &root,
        "Source/Game/Private/Hero.cpp",
        "#include \"Hero.h\"\nvoid AHero::Jump() {}\nstatic void JumpHelper() {}\n",
    );
    write(
        &root,
        "Source/Game/Public/Jumper.h",
        "struct FJumper { void Run(); };\n#define JUMP_MAX 3\n",
    );
    let files = Arc::new(ProjectFiles::new(&root, &[], &[]));
    let db = dir.path().join("db").join("i.db");
    let index = Index::open(files, &db, IndexOptions::default(), |_| {}).unwrap();
    assert!(index.wait_until_ready(Duration::from_secs(20)));
    (dir, index)
}

fn found(index: &Index, picker: &mut SymbolPicker, q: &str) -> Vec<String> {
    index
        .search_symbols(picker, q, MAX_SYMBOL_RESULTS)
        .iter()
        .map(|m| {
            format!(
                "{} {}",
                m.hit.symbol.kind.as_str(),
                m.hit.symbol.qualified_name
            )
        })
        .collect()
}

#[test]
fn the_picker_matches_names_fuzzily_and_ranks_types_first() {
    let (_dir, index) = project();
    let mut picker = index.symbol_picker();
    let r = found(&index, &mut picker, "jump");
    // `AHero::Jump` once, though declared in the header and defined in the .cpp.
    assert_eq!(r.iter().filter(|s| *s == "method AHero::Jump").count(), 1);
    assert!(r.contains(&"function JumpHelper".to_string()));
    assert!(r.contains(&"struct FJumper".to_string()));
    assert!(r.contains(&"macro JUMP_MAX".to_string()));
    // A fuzzy query: initials of the words.
    let r = found(&index, &mut picker, "ahjp");
    assert_eq!(r.first().map(String::as_str), Some("method AHero::Jump"));
}

#[test]
fn a_scoped_query_matches_the_qualified_name() {
    let (_dir, index) = project();
    let mut picker = index.symbol_picker();
    let r = found(&index, &mut picker, "AHero::Ju");
    assert_eq!(r, ["method AHero::Jump"]);
    let r = found(&index, &mut picker, "AHero::EMode::");
    assert_eq!(
        r,
        [
            "enum_value AHero::EMode::On",
            "enum_value AHero::EMode::Off"
        ]
    );
}

#[test]
fn the_definition_is_the_one_shown() {
    let (_dir, index) = project();
    let mut picker = index.symbol_picker();
    let m = &index.search_symbols(&mut picker, "AHero::Jump", 5)[0];
    assert_eq!(m.hit.file, "Source/Game/Private/Hero.cpp");
    assert!(m.hit.symbol.is_definition);
}

#[test]
fn the_matched_positions_are_reported_for_highlighting() {
    let (_dir, index) = project();
    let mut picker = index.symbol_picker();
    let m = &index.search_symbols(&mut picker, "hero", 5)[0];
    assert_eq!(m.hit.symbol.qualified_name, "AHero");
    assert_eq!(m.indices, [1, 2, 3, 4]);
}

#[test]
fn an_empty_query_or_no_match_gives_nothing() {
    let (_dir, index) = project();
    let mut picker = index.symbol_picker();
    assert!(found(&index, &mut picker, "").is_empty());
    assert!(found(&index, &mut picker, "   ").is_empty());
    assert!(found(&index, &mut picker, "zzzzqqq").is_empty());
    assert!(picker.len() > 5);
}

#[test]
fn results_are_capped() {
    let (_dir, index) = project();
    let mut picker = index.symbol_picker();
    assert_eq!(index.search_symbols(&mut picker, "e", 3).len(), 3);
}

#[test]
fn the_outline_of_a_header_and_of_its_source() {
    let (_dir, index) = project();
    assert_eq!(
        labels(&index.outline("Source/Game/Public/Hero.h")),
        [
            "AHero", "  Jump", "  Health", "  EMode", "    On", "    Off"
        ]
    );
    assert_eq!(
        labels(&index.outline("Source/Game/Private/Hero.cpp")),
        ["AHero::Jump", "JumpHelper"]
    );
    assert!(index.outline("Source/Nope.h").is_empty());
}

#[test]
fn a_csharp_outline_nests_by_dotted_scopes() {
    let dot = |container: &str, name: &str, kind: SymbolKind, line: u32| {
        let mut s = sym(container, name, kind, line);
        s.qualified_name = if container.is_empty() {
            name.into()
        } else {
            format!("{container}.{name}")
        };
        s
    };
    let o = outline_of(vec![
        dot("", "Acme", SymbolKind::Namespace, 1),
        dot("Acme", "IService", SymbolKind::Interface, 2),
        dot("Acme.IService", "Run", SymbolKind::Method, 3),
        dot("Acme", "Service", SymbolKind::Class, 6),
        dot("Acme.Service", "Total", SymbolKind::Property, 7),
        dot("Acme.Service", "Mode", SymbolKind::Enum, 8),
        dot("Acme.Service.Mode", "Fast", SymbolKind::EnumValue, 8),
    ]);
    assert_eq!(
        labels(&o),
        [
            "Acme",
            "  IService",
            "    Run",
            "  Service",
            "    Total",
            "    Mode",
            "      Fast"
        ]
    );
}

#[test]
fn a_dotted_namespace_that_is_not_in_the_file_stays_in_the_label() {
    let mut s = sym("Acme.Billing", "Invoice", SymbolKind::Class, 1);
    s.qualified_name = "Acme.Billing.Invoice".into();
    let o = outline_of(vec![s]);
    assert_eq!(labels(&o), ["Acme.Billing.Invoice"]);
}

#[test]
fn csharp_symbols_are_found_by_their_dotted_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Net");
    write(
        &root,
        "Billing/Invoice.cs",
        "namespace Acme.Billing;\npublic class Invoice\n{\n    public decimal Total { get; set; }\n    public void Pay() { }\n}\npublic interface IPayable { void Pay(); }\n",
    );
    let files = Arc::new(ProjectFiles::new(&root, &[], &[]));
    let db = dir.path().join("db").join("i.db");
    let index = Index::open(files, &db, IndexOptions::default(), |_| {}).unwrap();
    assert!(index.wait_until_ready(Duration::from_secs(20)));

    let mut picker = index.symbol_picker();
    let r = found(&index, &mut picker, "Invoice.Tot");
    assert_eq!(r, ["property Acme.Billing.Invoice.Total"]);
    let r = found(&index, &mut picker, "ipay");
    assert_eq!(
        r.first().map(String::as_str),
        Some("interface Acme.Billing.IPayable")
    );
    assert_eq!(
        labels(&index.outline("Billing/Invoice.cs")),
        [
            "Acme.Billing",
            "  Invoice",
            "    Total",
            "    Pay",
            "  IPayable",
            "    Pay"
        ]
    );
}

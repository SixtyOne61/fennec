use super::*;
use crate::symbols::{Symbol, SymbolKind};
use fennec_files::ProjectFiles;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

fn hit(
    file: &str,
    container: &str,
    name: &str,
    kind: SymbolKind,
    line: u32,
    def: bool,
) -> SymbolHit {
    SymbolHit {
        file: file.into(),
        engine: false,
        symbol: Symbol {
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
            is_definition: def,
            end_line: line,
        },
    }
}

fn query<'a>(file: &'a str, name: &'a str, qualifier: &'a str) -> DefinitionQuery<'a> {
    DefinitionQuery {
        file,
        name,
        qualifier,
    }
}

fn files(d: &Definitions) -> Vec<String> {
    d.candidates
        .iter()
        .map(|h| format!("{}:{}", h.file, h.symbol.line))
        .collect()
}

#[test]
fn the_same_file_beats_the_rest_of_the_project() {
    let hits = vec![
        hit("B.h", "", "FThing", SymbolKind::Struct, 1, true),
        hit("A.cpp", "", "FThing", SymbolKind::Struct, 9, true),
    ];
    let d = rank_definitions(hits, &query("A.cpp", "FThing", ""), &HashMap::new());
    assert_eq!(files(&d), ["A.cpp:9", "B.h:1"]);
    assert!(d.decisive);
}

#[test]
fn a_class_beats_its_own_constructor() {
    // F12 on `AHero` in its header: the class, its constructor declared in
    // the class and defined in the .cpp all share the name.
    let hits = vec![
        hit("Hero.cpp", "AHero", "AHero", SymbolKind::Method, 5, true),
        hit("Hero.h", "AHero", "AHero", SymbolKind::Method, 9, false),
        hit("Hero.h", "", "AHero", SymbolKind::Class, 3, true),
    ];
    let d = rank_definitions(hits, &query("Hero.h", "AHero", ""), &HashMap::new());
    assert_eq!(files(&d)[0], "Hero.h:3");
    assert!(d.decisive);
}

#[test]
fn a_written_scope_keeps_the_constructors() {
    // `AHero::AHero` is the constructor, not the class.
    let hits = vec![
        hit("Hero.cpp", "AHero", "AHero", SymbolKind::Method, 5, true),
        hit("Hero.h", "AHero", "AHero", SymbolKind::Method, 9, false),
        hit("Hero.h", "", "AHero", SymbolKind::Class, 3, true),
    ];
    let d = rank_definitions(hits, &query("Hero.cpp", "AHero", "AHero"), &HashMap::new());
    assert_eq!(files(&d), ["Hero.cpp:5", "Hero.h:9"]);
}

#[test]
fn constructors_stay_when_there_is_no_class() {
    let hits = vec![
        hit("Hero.cpp", "AHero", "AHero", SymbolKind::Method, 5, true),
        hit("Hero.h", "AHero", "AHero", SymbolKind::Method, 9, false),
    ];
    let d = rank_definitions(hits, &query("Other.cpp", "AHero", ""), &HashMap::new());
    assert_eq!(d.candidates.len(), 2);
}

#[test]
fn a_method_that_only_shares_the_name_with_a_class_is_not_a_constructor() {
    let hits = vec![
        hit("Hero.h", "", "Hit", SymbolKind::Struct, 3, true),
        hit("Other.h", "AOther", "Hit", SymbolKind::Method, 9, true),
    ];
    let d = rank_definitions(hits, &query("c.cpp", "Hit", ""), &HashMap::new());
    assert_eq!(d.candidates.len(), 2);
    assert!(!d.decisive);
}

#[test]
fn an_included_file_beats_a_file_that_is_not_included() {
    let hits = vec![
        hit("Far/Thing.h", "", "FThing", SymbolKind::Struct, 1, true),
        hit("Near/Thing.h", "", "FThing", SymbolKind::Struct, 1, true),
        hit(
            "Indirect/Thing.h",
            "",
            "FThing",
            SymbolKind::Struct,
            1,
            true,
        ),
    ];
    let included = HashMap::from([
        ("Near/Thing.h".to_string(), 2),
        ("Indirect/Thing.h".to_string(), 1),
    ]);
    let d = rank_definitions(hits, &query("A.cpp", "FThing", ""), &included);
    assert_eq!(
        files(&d),
        ["Near/Thing.h:1", "Indirect/Thing.h:1", "Far/Thing.h:1"]
    );
    assert!(d.decisive);
}

#[test]
fn the_written_scope_picks_its_own_members() {
    let hits = vec![
        hit("Hero.h", "AHero", "Jump", SymbolKind::Method, 5, false),
        hit("Enemy.h", "AEnemy", "Jump", SymbolKind::Method, 7, false),
        hit("Hero.cpp", "AHero", "Jump", SymbolKind::Method, 3, true),
    ];
    let d = rank_definitions(hits, &query("Other.cpp", "Jump", "AEnemy"), &HashMap::new());
    assert_eq!(files(&d), ["Enemy.h:7"], "the other classes are left out");
    assert!(d.decisive);
}

#[test]
fn a_scope_matches_the_end_of_the_container() {
    let hits = vec![
        hit("a.h", "Game::AHero", "Jump", SymbolKind::Method, 1, true),
        hit("b.h", "Other::AHero", "Jump", SymbolKind::Method, 1, true),
        hit("c.h", "Game::Hero2", "Jump", SymbolKind::Method, 1, true),
    ];
    let d = rank_definitions(
        hits.clone(),
        &query("x.cpp", "Jump", "AHero"),
        &HashMap::new(),
    );
    assert_eq!(files(&d).len(), 2, "AHero in both namespaces");
    assert!(!d.decisive);
    let d = rank_definitions(
        hits.clone(),
        &query("x.cpp", "Jump", "Game::AHero"),
        &HashMap::new(),
    );
    assert_eq!(files(&d), ["a.h:1"]);
    let d = rank_definitions(
        hits.clone(),
        &query("x.cpp", "Jump", "::Game::AHero"),
        &HashMap::new(),
    );
    assert_eq!(files(&d), ["a.h:1"]);
    // `Hero` is not the end of `AHero`.
    let d = rank_definitions(hits, &query("x.cpp", "Jump", "Hero"), &HashMap::new());
    assert_eq!(
        d.candidates.len(),
        3,
        "no scope matches: nothing is filtered"
    );
}

#[test]
fn a_scope_that_matches_nothing_filters_nothing() {
    let hits = vec![hit("a.h", "AHero", "Jump", SymbolKind::Method, 1, true)];
    let d = rank_definitions(hits, &query("x.cpp", "Jump", "Super"), &HashMap::new());
    assert_eq!(files(&d), ["a.h:1"]);
    assert!(d.decisive);
}

#[test]
fn a_declaration_in_the_current_header_leads_to_its_body() {
    // Ctrl+click on `Jump` declared in Hero.h: the body is in Hero.cpp.
    let hits = vec![
        hit("Hero.h", "AHero", "Jump", SymbolKind::Method, 8, false),
        hit("Hero.cpp", "AHero", "Jump", SymbolKind::Method, 2, true),
        hit("Enemy.cpp", "AEnemy", "Jump", SymbolKind::Method, 4, true),
    ];
    let d = rank_definitions(hits, &query("Hero.h", "Jump", ""), &HashMap::new());
    assert_eq!(files(&d)[..2], ["Hero.cpp:2", "Hero.h:8"]);
    assert!(d.decisive);
}

#[test]
fn a_declaration_without_a_body_is_still_found() {
    let hits = vec![
        hit("Hero.h", "AHero", "Jump", SymbolKind::Method, 8, false),
        hit("Enemy.cpp", "AEnemy", "Jump", SymbolKind::Method, 4, true),
    ];
    let d = rank_definitions(hits, &query("Hero.h", "Jump", ""), &HashMap::new());
    assert_eq!(files(&d), ["Hero.h:8", "Enemy.cpp:4"]);
    assert!(d.decisive);
}

#[test]
fn a_definition_comes_before_its_declaration_and_wins() {
    let hits = vec![
        hit("Hero.h", "AHero", "Jump", SymbolKind::Method, 8, false),
        hit("Hero.cpp", "AHero", "Jump", SymbolKind::Method, 2, true),
    ];
    let d = rank_definitions(hits, &query("Other.cpp", "Jump", ""), &HashMap::new());
    assert_eq!(files(&d), ["Hero.cpp:2", "Hero.h:8"]);
    assert!(d.decisive, "a declaration and its definition are one thing");
}

#[test]
fn a_declaration_in_an_included_header_leads_to_its_distant_definition() {
    let hits = vec![
        hit("Hero.h", "AHero", "Jump", SymbolKind::Method, 8, false),
        hit("Hero.cpp", "AHero", "Jump", SymbolKind::Method, 2, true),
    ];
    let included = HashMap::from([("Hero.h".to_string(), 2)]);
    let d = rank_definitions(hits, &query("Other.cpp", "Jump", ""), &included);
    assert_eq!(files(&d), ["Hero.cpp:2", "Hero.h:8"]);
    assert!(d.decisive);
}

#[test]
fn overloads_are_not_decisive() {
    let hits = vec![
        hit("Hero.h", "AHero", "Hit", SymbolKind::Method, 8, false),
        hit("Hero.h", "AHero", "Hit", SymbolKind::Method, 9, false),
    ];
    let d = rank_definitions(hits, &query("Other.cpp", "Hit", ""), &HashMap::new());
    assert_eq!(d.candidates.len(), 2);
    assert!(!d.decisive);

    // Two definitions in the same tier are ambiguous too.
    let hits = vec![
        hit("a.cpp", "A", "Hit", SymbolKind::Method, 1, true),
        hit("a.cpp", "A", "Hit", SymbolKind::Method, 9, true),
    ];
    assert!(!rank_definitions(hits, &query("a.cpp", "Hit", ""), &HashMap::new()).decisive);
}

#[test]
fn the_same_name_for_different_things_is_not_decisive() {
    let hits = vec![
        hit("a.h", "", "Value", SymbolKind::Function, 1, false),
        hit("b.h", "", "Value", SymbolKind::Struct, 1, true),
    ];
    let d = rank_definitions(hits, &query("c.cpp", "Value", ""), &HashMap::new());
    assert!(!d.decisive);
}

#[test]
fn the_project_comes_before_the_engine() {
    let mut engine = hit(
        "Engine/Public/Actor.h",
        "",
        "AActor",
        SymbolKind::Class,
        1,
        true,
    );
    engine.engine = true;
    let project = hit("Source/Actor.h", "", "AActor", SymbolKind::Class, 1, true);
    let d = rank_definitions(
        vec![engine, project],
        &query("x.cpp", "AActor", ""),
        &HashMap::new(),
    );
    assert_eq!(d.candidates[0].file, "Source/Actor.h");
    assert!(d.decisive);
}

#[test]
fn nothing_found_is_not_decisive() {
    let d = rank_definitions(Vec::new(), &query("a.cpp", "Nope", ""), &HashMap::new());
    assert!(d.candidates.is_empty() && !d.decisive);
}

#[test]
fn includes_are_made_relative_to_the_including_file() {
    assert_eq!(normalize_include("Source/G/Private/A.cpp", "A.h"), "A.h");
    assert_eq!(
        normalize_include("Source/G/Private/A.cpp", "../Public/A.h"),
        "Source/G/Public/A.h"
    );
    assert_eq!(
        normalize_include("Source/G/Private/A.cpp", "./Sub/B.h"),
        "Source/G/Private/Sub/B.h"
    );
    assert_eq!(normalize_include("A.cpp", "Sub\\B.h"), "Sub/B.h");
    assert_eq!(normalize_include("A.cpp", "../B.h"), "B.h");
}

#[test]
fn a_module_is_the_folder_after_source() {
    assert_eq!(
        module_of("Source/MyGame/Public/Foo.h"),
        Some("Source/MyGame")
    );
    assert_eq!(
        module_of("Plugins/P/Source/PMod/Private/a.cpp"),
        Some("Plugins/P/Source/PMod")
    );
    assert_eq!(module_of("source/mygame/a.h"), Some("source/mygame"));
    assert_eq!(module_of("Tools/a.h"), None);
    assert_eq!(module_of("Source"), None);
}

#[test]
fn include_ties_go_to_the_same_folder_then_the_same_module() {
    let all = vec![
        "Source/Other/Public/Hero.h".to_string(),
        "Source/Game/Public/Deep/Er/Hero.h".to_string(),
        "Source/Game/Public/Hero.h".to_string(),
        "Source/Game/Private/Hero.h".to_string(),
    ];
    // Same folder first.
    let r = rank_includes("Source/Game/Private/Hero.cpp", all.clone());
    assert_eq!(r[0], "Source/Game/Private/Hero.h");
    // Then the same module, the shortest path first.
    assert_eq!(r[1], "Source/Game/Public/Hero.h");
    assert_eq!(r[3], "Source/Other/Public/Hero.h");
    // From another module: its own.
    let r = rank_includes("Source/Other/Private/X.cpp", all);
    assert_eq!(r[0], "Source/Other/Public/Hero.h");
}

#[test]
fn a_suffix_is_matched_on_whole_folders_and_ignoring_case() {
    assert!(ends_with_path("Source/X/A/B.h", "A/B.h"));
    assert!(ends_with_path("Source/X/a/b.H", "A/B.h"));
    assert!(ends_with_path("B.h", "B.h"));
    assert!(!ends_with_path("Source/X/DA/B.h", "A/B.h"));
}

// ------------------------------------------------------------ with an index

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
        "#pragma once\n#include \"Util/Base.h\"\nclass GAME_API AHero : public ABase\n{\npublic:\n\tvoid Jump();\n\tvoid Hit(int);\n\tvoid Hit(float);\n};\n",
    );
    write(
        &root,
        "Source/Game/Private/Hero.cpp",
        "#include \"Hero.h\"\n#include \"Missing.generated.h\"\nvoid AHero::Jump() {}\nvoid AHero::Hit(int) {}\nvoid AHero::Hit(float) {}\n",
    );
    write(
        &root,
        "Source/Game/Public/Util/Base.h",
        "#pragma once\n#include \"Deep.h\"\nclass ABase { public: void Jump(); };\n",
    );
    write(
        &root,
        "Source/Game/Public/Util/Deep.h",
        "struct FDeep { int x; };\n",
    );
    write(
        &root,
        "Source/Other/Public/Hero.h",
        "class AOtherHero {};\n",
    );
    write(
        &root,
        "Source/Other/Private/Use.cpp",
        "#include \"Hero.h\"\nvoid F() { }\n",
    );
    let files = Arc::new(ProjectFiles::new(&root, &[], &[]));
    let db = dir.path().join("db").join("i.db");
    let index = Index::open(files, &db, crate::IndexOptions::default(), |_| {}).unwrap();
    assert!(index.wait_until_ready(Duration::from_secs(20)));
    (dir, index)
}

#[test]
fn an_include_resolves_by_suffix_inside_the_project() {
    let (_dir, index) = project();
    assert_eq!(
        index
            .resolve_include("Source/Game/Public/Hero.h", "Util/Base.h")
            .as_deref(),
        Some("Source/Game/Public/Util/Base.h")
    );
    // Case does not matter on Windows.
    assert_eq!(
        index
            .resolve_include("Source/Game/Public/Hero.h", "util/base.h")
            .as_deref(),
        Some("Source/Game/Public/Util/Base.h")
    );
    assert_eq!(
        index.resolve_include("Source/Game/Public/Hero.h", "CoreMinimal.h"),
        None
    );
    assert_eq!(
        index.resolve_include("Source/Game/Private/Hero.cpp", "Missing.generated.h"),
        None
    );
}

#[test]
fn an_include_with_several_matches_prefers_the_including_module() {
    let (_dir, index) = project();
    assert_eq!(
        index
            .resolve_include("Source/Game/Private/Hero.cpp", "Hero.h")
            .as_deref(),
        Some("Source/Game/Public/Hero.h")
    );
    assert_eq!(
        index
            .resolve_include("Source/Other/Private/Use.cpp", "Hero.h")
            .as_deref(),
        Some("Source/Other/Public/Hero.h")
    );
    assert_eq!(
        index
            .resolve_include_all("Source/Other/Private/Use.cpp", "Hero.h")
            .len(),
        2
    );
}

#[test]
fn included_files_are_direct_or_indirect() {
    let (_dir, index) = project();
    let inc = index.included_files("Source/Game/Private/Hero.cpp");
    assert_eq!(inc.get("Source/Game/Public/Hero.h"), Some(&2));
    assert_eq!(inc.get("Source/Game/Public/Util/Base.h"), Some(&1));
    assert_eq!(inc.get("Source/Game/Public/Util/Deep.h"), Some(&1));
    assert!(!inc.contains_key("Source/Other/Public/Hero.h"));
}

#[test]
fn go_to_definition_from_the_implementation_file() {
    let (_dir, index) = project();
    // In Hero.cpp, `Jump` is AHero::Jump defined right here, or ABase::Jump
    // in an included header: the same file wins.
    let d = index.definitions(&query("Source/Game/Private/Hero.cpp", "Jump", ""));
    assert!(d.decisive);
    assert_eq!(d.candidates[0].file, "Source/Game/Private/Hero.cpp");
    assert_eq!(d.candidates[0].symbol.qualified_name, "AHero::Jump");

    // With the scope written, only that class: its definition, then declaration.
    let d = index.definitions(&query("Source/Other/Private/Use.cpp", "Jump", "ABase"));
    assert_eq!(files(&d), ["Source/Game/Public/Util/Base.h:3"]);
    assert!(d.decisive);
}

#[test]
fn go_to_definition_asks_when_it_cannot_choose() {
    let (_dir, index) = project();
    // `Hit` has two overloads.
    let d = index.definitions(&query("Source/Game/Private/Hero.cpp", "Hit", ""));
    assert!(!d.decisive);
    assert_eq!(d.candidates.len(), 4);
    // An identifier the index does not know.
    let d = index.definitions(&query("Source/Game/Private/Hero.cpp", "Unknown", ""));
    assert!(d.candidates.is_empty());
}

#[test]
fn who_includes_lists_the_lines_that_mean_this_file() {
    let (_dir, index) = project();
    let refs = |f: &str| {
        index
            .who_includes(f)
            .into_iter()
            .map(|r| format!("{}:{} {}", r.file, r.line, r.include))
            .collect::<Vec<_>>()
    };
    // `Hero.h` written in the Game module means the Game header, in the
    // Other module its own: each is listed under the right file.
    assert_eq!(
        refs("Source/Game/Public/Hero.h"),
        ["Source/Game/Private/Hero.cpp:1 Hero.h"]
    );
    assert_eq!(
        refs("Source/Other/Public/Hero.h"),
        ["Source/Other/Private/Use.cpp:1 Hero.h"]
    );
    assert_eq!(
        refs("Source/Game/Public/Util/Base.h"),
        ["Source/Game/Public/Hero.h:2 Util/Base.h"]
    );
    assert!(refs("Source/Other/Private/Use.cpp").is_empty());
}

#[test]
fn a_header_and_its_source_are_found_through_the_index() {
    let (_dir, index) = project();
    assert_eq!(
        index.counterparts("Source/Game/Public/Hero.h"),
        ["Source/Game/Private/Hero.cpp"]
    );
    assert_eq!(
        index.counterparts("Source/Game/Private/Hero.cpp"),
        ["Source/Game/Public/Hero.h", "Source/Other/Public/Hero.h"]
    );
    assert!(
        index
            .counterparts("Source/Other/Private/Use.cpp")
            .is_empty()
    );
    assert!(index.counterparts("README.md").is_empty());
}

// C# scopes are joined with `.`; the ranking treats it like `::`.

fn cs_hit(
    file: &str,
    container: &str,
    name: &str,
    kind: SymbolKind,
    line: u32,
    def: bool,
) -> SymbolHit {
    let mut h = hit(file, container, name, kind, line, def);
    h.symbol.qualified_name = if container.is_empty() {
        name.into()
    } else {
        format!("{container}.{name}")
    };
    h
}

#[test]
fn a_dotted_qualifier_picks_the_type_it_names() {
    let hits = vec![
        cs_hit(
            "Billing/Invoice.cs",
            "Acme.Billing.Invoice",
            "Total",
            SymbolKind::Property,
            5,
            true,
        ),
        cs_hit(
            "Sales/Order.cs",
            "Acme.Sales.Order",
            "Total",
            SymbolKind::Property,
            8,
            true,
        ),
    ];
    let d = rank_definitions(
        hits.clone(),
        &query("Other.cs", "Total", "Order"),
        &HashMap::new(),
    );
    assert_eq!(files(&d), ["Sales/Order.cs:8"]);
    assert!(d.decisive);
    let d = rank_definitions(
        hits.clone(),
        &query("Other.cs", "Total", "Acme.Billing.Invoice"),
        &HashMap::new(),
    );
    assert_eq!(files(&d), ["Billing/Invoice.cs:5"]);
    // A variable (`invoice.Total`) names no scope: both stay, no jump.
    let d = rank_definitions(
        hits,
        &query("Other.cs", "Total", "invoice"),
        &HashMap::new(),
    );
    assert_eq!(d.candidates.len(), 2);
    assert!(!d.decisive);
}

#[test]
fn a_dotted_qualifier_does_not_match_a_longer_name() {
    let hits = vec![cs_hit(
        "A.cs",
        "Acme.MyOrder",
        "Total",
        SymbolKind::Property,
        1,
        true,
    )];
    let d = rank_definitions(hits, &query("B.cs", "Total", "Order"), &HashMap::new());
    // No scope matches: the only candidate is still offered.
    assert_eq!(d.candidates.len(), 1);
}

#[test]
fn a_csharp_class_beats_its_constructor_and_an_interface_is_a_type() {
    let hits = vec![
        cs_hit("Hero.cs", "Game.Hero", "Hero", SymbolKind::Method, 4, true),
        cs_hit("Hero.cs", "Game", "Hero", SymbolKind::Class, 2, true),
    ];
    let d = rank_definitions(hits, &query("Use.cs", "Hero", ""), &HashMap::new());
    assert_eq!(files(&d), ["Hero.cs:2"]);
    assert!(d.decisive);

    let hits = vec![
        cs_hit("IHero.cs", "Game", "IHero", SymbolKind::Interface, 2, true),
        cs_hit(
            "IHero.cs",
            "Game.IHero",
            "IHero",
            SymbolKind::Method,
            3,
            true,
        ),
    ];
    let d = rank_definitions(hits, &query("Use.cs", "IHero", ""), &HashMap::new());
    assert_eq!(files(&d), ["IHero.cs:2"]);
}

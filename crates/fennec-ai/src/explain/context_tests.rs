use super::*;
use std::collections::HashMap;

#[derive(Default)]
struct Fake {
    files: HashMap<String, String>,
    symbols: Vec<(String, Symbol, bool)>,
}

impl Fake {
    fn file(mut self, path: &str, text: &str) -> Self {
        self.files.insert(path.into(), text.into());
        self
    }

    fn sym(
        mut self,
        file: &str,
        qualified: &str,
        kind: SymbolKind,
        line: u32,
        end: u32,
        definition: bool,
    ) -> Self {
        let name = qualified.rsplit("::").next().unwrap().to_string();
        let container = qualified
            .rsplit_once("::")
            .map(|(c, _)| c.to_string())
            .unwrap_or_default();
        self.symbols.push((
            file.into(),
            Symbol {
                name,
                qualified_name: qualified.into(),
                kind,
                container,
                line,
                column: 0,
                is_definition: definition,
                end_line: end,
            },
            false,
        ));
        self
    }
}

impl CodeSource for Fake {
    fn read(&self, file: &str) -> Option<String> {
        self.files.get(file).cloned()
    }
    fn symbols_in_file(&self, file: &str) -> Vec<Symbol> {
        self.symbols
            .iter()
            .filter(|(f, _, _)| f == file)
            .map(|(_, s, _)| s.clone())
            .collect()
    }
    fn symbols_named(&self, name: &str) -> Vec<SymbolHit> {
        self.symbols
            .iter()
            .filter(|(_, s, _)| s.name == name)
            .map(|(f, s, engine)| SymbolHit {
                file: f.clone(),
                symbol: s.clone(),
                engine: *engine,
            })
            .collect()
    }
    fn resolve(&self, path: &str) -> Option<String> {
        let path = path.replace('\\', "/");
        self.files
            .keys()
            .find(|k| path.ends_with(k.as_str()))
            .cloned()
    }
}

fn lines(n: u32, prefix: &str) -> String {
    (1..=n)
        .map(|i| format!("{prefix}{i}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A spawner in a header and its source: `SpawnNPC` uses a type declared in
/// another header and a function defined in another source.
fn project() -> Fake {
    let cpp = "\
#include \"Spawner.h\"

void ASpawner::Tick()
{
}

void ASpawner::SpawnNPC()
{
    UNpcRegistry* registry = GetRegistry();
    registry->Add(NpcId);
    PlaceNpc(registry);
}
";
    let spawner_h = "\
class ASpawner : public AActor
{
public:
    void SpawnNPC();
    void Tick();
};
";
    let registry_h = "\
class UNpcRegistry
{
public:
    void Add(int Id);
};
";
    Fake::default()
        .file("Source/Spawner.cpp", cpp)
        .file("Source/Spawner.h", spawner_h)
        .file("Source/NpcRegistry.h", registry_h)
        .file("Source/Place.cpp", "void PlaceNpc(UNpcRegistry* R)\n{\n}\n")
        .sym(
            "Source/Spawner.cpp",
            "ASpawner::Tick",
            SymbolKind::Method,
            3,
            5,
            true,
        )
        .sym(
            "Source/Spawner.cpp",
            "ASpawner::SpawnNPC",
            SymbolKind::Method,
            7,
            12,
            true,
        )
        .sym(
            "Source/Spawner.h",
            "ASpawner",
            SymbolKind::Class,
            1,
            6,
            true,
        )
        .sym(
            "Source/Spawner.h",
            "ASpawner::SpawnNPC",
            SymbolKind::Method,
            4,
            4,
            false,
        )
        .sym(
            "Source/NpcRegistry.h",
            "UNpcRegistry",
            SymbolKind::Class,
            1,
            5,
            true,
        )
        .sym(
            "Source/Place.cpp",
            "PlaceNpc",
            SymbolKind::Function,
            1,
            3,
            true,
        )
}

fn symbol(file: &str, line: u32) -> Target {
    Target::Symbol {
        file: file.into(),
        line,
    }
}

#[test]
fn a_symbol_comes_with_its_body_and_the_declarations_it_uses() {
    let c = build(&project(), &symbol("Source/Spawner.cpp", 9)).unwrap();
    assert_eq!(c.kind, TargetKind::Symbol);
    assert_eq!(c.title, "ASpawner::SpawnNPC");
    assert!(!c.truncated);
    // The body, numbered with the lines of the file.
    assert!(
        c.text.contains("7: void ASpawner::SpawnNPC()"),
        "{}",
        c.text
    );
    assert!(c.text.contains("11:     PlaceNpc(registry);"));
    assert!(
        !c.text.contains("ASpawner::Tick()"),
        "only the symbol's own lines"
    );
    // The type from another header, the function from another source.
    assert!(
        c.text
            .contains("// Source/NpcRegistry.h\n1: class UNpcRegistry")
    );
    assert!(c.text.contains("// Source/Place.cpp\n1: void PlaceNpc"));
    // Its own class too, but from the header, not the .cpp already shown.
    assert!(c.text.contains("// Source/Spawner.h\n1: class ASpawner"));
    assert_eq!(c.text.matches("// Source/Spawner.cpp").count(), 0);
}

#[test]
fn the_innermost_definition_at_the_line_is_the_symbol() {
    let fake = Fake::default()
        .file("A.h", &lines(30, "x"))
        .sym("A.h", "Outer", SymbolKind::Class, 1, 30, true)
        .sym("A.h", "Outer::Inner", SymbolKind::Method, 10, 20, true)
        .sym("A.h", "Outer::field", SymbolKind::Field, 12, 12, true);
    assert_eq!(
        build(&fake, &symbol("A.h", 15)).unwrap().title,
        "Outer::Inner"
    );
    assert_eq!(build(&fake, &symbol("A.h", 25)).unwrap().title, "Outer");
    // A field is not something to explain: its class is.
    assert_eq!(
        build(&fake, &symbol("A.h", 12)).unwrap().title,
        "Outer::Inner"
    );
}

#[test]
fn nothing_to_explain_is_an_error_not_an_empty_context() {
    let p = project();
    assert_eq!(
        build(&p, &symbol("Source/Missing.cpp", 1)),
        Err(ContextError::NoFile("Source/Missing.cpp".into()))
    );
    assert_eq!(
        build(&p, &symbol("Source/Spawner.cpp", 1)),
        Err(ContextError::NoSymbol {
            file: "Source/Spawner.cpp".into(),
            line: 1
        })
    );
    assert_eq!(
        build(
            &p,
            &Target::Error {
                message: "  \n ".into()
            }
        ),
        Err(ContextError::Empty)
    );
    assert_eq!(
        build(
            &p,
            &Target::File {
                file: "nope.cpp".into()
            }
        ),
        Err(ContextError::NoFile("nope.cpp".into()))
    );
}

#[test]
fn a_huge_body_is_cut_to_the_budget_and_leaves_room_for_declarations() {
    let mut body = String::from("void Big()\n{\n    UNpcRegistry* R = nullptr;\n");
    for i in 0..4000 {
        body.push_str(&format!("    DoSomethingWithAVeryLongName({i});\n"));
    }
    body.push_str("}\n");
    let fake = project().file("Source/Big.cpp", &body).sym(
        "Source/Big.cpp",
        "Big",
        SymbolKind::Function,
        1,
        4003,
        true,
    );
    let c = build(&fake, &symbol("Source/Big.cpp", 2)).unwrap();
    assert!(c.truncated);
    assert!(
        c.text.chars().count() <= CONTEXT_CHARS + 200,
        "{}",
        c.text.len()
    );
    assert!(c.text.contains("1: void Big()"), "the start is kept");
    assert!(!c.text.contains("4003:"), "the end is cut");
    assert!(
        c.text.contains("class UNpcRegistry"),
        "the declarations still fit"
    );
}

#[test]
fn a_file_comes_with_its_outline_and_its_start() {
    let c = build(
        &project(),
        &Target::File {
            file: "Source/Spawner.cpp".into(),
        },
    )
    .unwrap();
    assert_eq!(c.kind, TargetKind::File);
    assert_eq!(c.title, "Source/Spawner.cpp");
    assert!(c.text.contains("File: Source/Spawner.cpp (12 lines)"));
    assert!(c.text.contains("method ASpawner::Tick (line 3)"));
    assert!(c.text.contains("method ASpawner::SpawnNPC (line 7)"));
    assert!(c.text.contains("1: #include \"Spawner.h\""));
    assert!(!c.truncated);
}

#[test]
fn a_long_file_keeps_its_start_within_the_budget() {
    let fake = Fake::default()
        .file("Long.cpp", &lines(20_000, "    int Value = Compute("))
        .sym("Long.cpp", "Compute", SymbolKind::Function, 1, 20_000, true);
    let c = build(
        &fake,
        &Target::File {
            file: "Long.cpp".into(),
        },
    )
    .unwrap();
    assert!(c.truncated);
    assert!(c.text.chars().count() <= CONTEXT_CHARS + 200);
    assert!(c.text.contains("function Compute (line 1)"));
    assert!(c.text.contains("1:     int Value = Compute(1"));
    assert!(!c.text.contains("20000:"));
}

#[test]
fn a_msvc_error_comes_with_the_lines_around_it_and_the_symbols_it_names() {
    let message = r"Source\Spawner.cpp(10): error C2039: 'Add': is not a member of 'UNpcRegistry'";
    let c = build(
        &project(),
        &Target::Error {
            message: message.into(),
        },
    )
    .unwrap();
    assert_eq!(c.kind, TargetKind::Error);
    assert!(c.title.starts_with("Source\\Spawner.cpp(10): error C2039"));
    assert!(c.text.contains("Code around Source/Spawner.cpp:10:"));
    assert!(c.text.contains("10:     registry->Add(NpcId);"));
    assert!(
        c.text.contains("1: #include \"Spawner.h\""),
        "the window starts at line 1"
    );
    assert!(
        c.text.contains("// Source/NpcRegistry.h"),
        "the type it names"
    );
}

#[test]
fn an_unreal_ensure_gives_its_file_and_line_even_with_spaces_in_the_path() {
    let message = "LogOutputDevice: Error: Ensure condition failed: IsValid(World) \
        [File:D:\\My Projects\\Game\\Source\\Spawner.cpp] [Line: 9]\nStack:\nUNpcRegistry";
    let c = build(
        &project(),
        &Target::Error {
            message: message.into(),
        },
    )
    .unwrap();
    assert!(
        c.text.contains("Code around Source/Spawner.cpp:9:"),
        "{}",
        c.text
    );
}

#[test]
fn a_path_colon_line_is_found_too() {
    let message = "Source/Spawner.cpp:8:5: error: use of undeclared identifier 'registry'";
    let c = build(
        &project(),
        &Target::Error {
            message: message.into(),
        },
    )
    .unwrap();
    assert!(c.text.contains("Code around Source/Spawner.cpp:8:"));
}

#[test]
fn a_linker_error_gets_the_declarations_of_the_names_in_its_decorated_symbol() {
    let message = "Spawner.cpp.obj : error LNK2019: unresolved external symbol \
        \"void __cdecl PlaceNpc(void)\" (?PlaceNpc@@YAXXZ) referenced in function \
        \"public: void __cdecl ASpawner::SpawnNPC(void)\"";
    let c = build(
        &project(),
        &Target::Error {
            message: message.into(),
        },
    )
    .unwrap();
    assert!(!c.text.contains("Code around"), "no file and line in it");
    assert!(c.text.contains("// Source/Place.cpp"));
    assert!(
        c.text.contains("// Source/Spawner.h"),
        "ASpawner, from its header"
    );
}

#[test]
fn a_message_without_a_location_in_the_project_is_just_the_message() {
    let message = "LogStreaming: Error: Couldn't find file for package /Game/NPC/BP_Old";
    let c = build(
        &project(),
        &Target::Error {
            message: message.into(),
        },
    )
    .unwrap();
    assert_eq!(c.text, format!("Error:\n{message}"));
    assert!(!c.truncated);
}

#[test]
fn engine_symbols_and_nonsense_names_are_not_looked_up() {
    let mut fake = project();
    fake.symbols.push((
        "Engine/Actor.h".into(),
        Symbol {
            name: "AActor".into(),
            qualified_name: "AActor".into(),
            kind: SymbolKind::Class,
            container: String::new(),
            line: 1,
            column: 0,
            is_definition: true,
            end_line: 3,
        },
        true,
    ));
    fake.files
        .insert("Engine/Actor.h".into(), "class AActor {};".into());
    let message = Target::Error {
        message: "error: AActor has no member Foo, and PlaceNpc is not declared".into(),
    };
    let c = build(&fake, &message).unwrap();
    assert!(!c.text.contains("Engine/Actor.h"), "{}", c.text);
    assert!(
        c.text.contains("// Source/Place.cpp"),
        "the project's symbols are"
    );
    assert_eq!(
        identifiers("Error Warning HTTP Actor GetWorld ok x1"),
        ["Actor", "GetWorld"]
    );
}

#[test]
fn identifiers_are_unique_in_order_of_appearance() {
    assert_eq!(
        identifiers("UFoo::Bar(UFoo*, FBaz) FBaz->Qux_Two()"),
        ["UFoo", "FBaz", "Qux_Two"]
    );
}

fn selection(file: &str, start_line: u32, end_line: u32) -> Target {
    Target::Selection {
        file: file.into(),
        start_line,
        end_line,
    }
}

/// The project with the engine's `AActor` attached, as the index gives it.
fn with_engine() -> Fake {
    let mut fake = project().file(
        "Engine/Source/Runtime/Engine/Classes/GameFramework/Actor.h",
        "class AActor : public UObject\n{\npublic:\n    void Tick(float DeltaSeconds);\n};\n",
    );
    fake.symbols.push((
        "Engine/Source/Runtime/Engine/Classes/GameFramework/Actor.h".into(),
        Symbol {
            name: "AActor".into(),
            qualified_name: "AActor".into(),
            kind: SymbolKind::Class,
            container: String::new(),
            line: 1,
            column: 0,
            is_definition: true,
            end_line: 5,
        },
        true,
    ));
    fake
}

#[test]
fn a_selection_is_its_whole_lines_numbered_with_the_definition_around_it() {
    let c = build(&project(), &selection("Source/Spawner.cpp", 9, 10)).unwrap();
    assert_eq!(c.kind, TargetKind::Selection);
    assert_eq!(c.title, "Source/Spawner.cpp:9-10");
    assert!(!c.truncated);
    assert!(c.text.starts_with("Selection: Source/Spawner.cpp:9-10\n"));
    assert!(
        c.text
            .contains("Inside: ASpawner::SpawnNPC (method), Source/Spawner.cpp:7-12"),
        "{}",
        c.text
    );
    assert!(
        c.text.contains(
            "9:     UNpcRegistry* registry = GetRegistry();\n10:     registry->Add(NpcId);"
        )
    );
    assert!(!c.text.contains("8: {"), "only the selected lines");
    assert!(!c.text.contains("11:"), "only the selected lines");
    // The type it names, from its header.
    assert!(
        c.text
            .contains("// Source/NpcRegistry.h\n1: class UNpcRegistry"),
        "{}",
        c.text
    );
}

#[test]
fn a_selection_is_put_in_order_and_kept_within_the_file() {
    let p = project();
    // Backwards (selected upwards) and past the end of the file.
    let c = build(&p, &selection("Source/Spawner.cpp", 40, 11)).unwrap();
    assert_eq!(c.title, "Source/Spawner.cpp:11-12");
    assert!(c.text.contains("11:     PlaceNpc(registry);\n12: }"));
    // One line.
    let one = build(&p, &selection("Source/Spawner.cpp", 0, 1)).unwrap();
    assert_eq!(one.title, "Source/Spawner.cpp:1");
    assert!(!one.text.contains("Inside:"), "no definition around line 1");
    // Nothing there: past the end, or only blank lines.
    assert_eq!(
        build(&p, &selection("Source/Spawner.cpp", 50, 60)),
        Err(ContextError::Empty)
    );
    assert_eq!(
        build(&p, &selection("Source/Spawner.cpp", 2, 2)),
        Err(ContextError::Empty)
    );
    assert_eq!(
        build(&p, &selection("Source/Nope.cpp", 1, 2)),
        Err(ContextError::NoFile("Source/Nope.cpp".into()))
    );
}

#[test]
fn a_huge_selection_is_cut_to_the_budget_and_leaves_room_for_declarations() {
    let mut body = String::from("UNpcRegistry* R = nullptr;\n");
    for i in 0..4000 {
        body.push_str(&format!("DoSomethingWithAVeryLongName({i});\n"));
    }
    let fake = project().file("Source/Big.cpp", &body);
    let c = build(&fake, &selection("Source/Big.cpp", 1, 4001)).unwrap();
    assert!(c.truncated);
    assert!(c.text.chars().count() <= CONTEXT_CHARS + 200);
    assert!(c.text.contains("1: UNpcRegistry* R = nullptr;"));
    assert!(!c.text.contains("4001:"), "the end is cut");
    assert!(
        c.text.contains("class UNpcRegistry"),
        "the declarations still fit"
    );
}

#[test]
fn a_selection_gets_engine_declarations_after_the_projects() {
    let fake = with_engine().file(
        "Source/Use.cpp",
        "void Use(AActor* Actor, UNpcRegistry* R)\n{\n}\n",
    );
    let c = build(&fake, &selection("Source/Use.cpp", 1, 1)).unwrap();
    assert!(
        c.text.contains(
            "// Engine/Source/Runtime/Engine/Classes/GameFramework/Actor.h\n1: class AActor"
        ),
        "{}",
        c.text
    );
    assert!(c.text.contains("// Source/NpcRegistry.h"));
    // An error still looks up the project only.
    let error = build(
        &fake,
        &Target::Error {
            message: "error: AActor is not UNpcRegistry".into(),
        },
    )
    .unwrap();
    assert!(!error.text.contains("Engine/"));
}

#[test]
fn an_engine_header_can_be_explained_with_its_engine_path() {
    let fake = with_engine();
    let header = "Engine/Source/Runtime/Engine/Classes/GameFramework/Actor.h";
    let file = build(
        &fake,
        &Target::File {
            file: header.into(),
        },
    )
    .unwrap();
    assert_eq!(file.title, header);
    assert!(file.text.contains("class AActor (line 1)"));
    let symbol = build(&fake, &symbol(header, 4)).unwrap();
    assert_eq!(symbol.title, "AActor");
    assert!(symbol.text.contains(&format!("{header}:1-5")));
    let lines = build(&fake, &selection(header, 4, 4)).unwrap();
    assert_eq!(lines.title, format!("{header}:4"));
    assert!(lines.text.contains("4:     void Tick(float DeltaSeconds);"));
}

#[test]
fn engine_files_are_told_apart_by_their_first_folder() {
    assert!(is_engine_file(
        "Engine/Source/Runtime/Core/Public/Misc/Guid.h"
    ));
    assert!(is_engine_file("engine/Plugins/X/Source/Public/X.h"));
    assert!(!is_engine_file("Source/Engine/A.h"));
    assert!(!is_engine_file("EngineStuff/A.h"));
}

fn passage(file: &str, line: u32, end_line: u32, name: &str) -> Passage {
    Passage {
        file: file.into(),
        line,
        end_line,
        name: name.into(),
        kind: "method".into(),
    }
}

fn question(text: &str, passages: Vec<Passage>) -> Target {
    Target::Question {
        text: text.into(),
        passages,
    }
}

#[test]
fn a_question_shows_its_excerpts_numbered_in_the_search_order() {
    let fake = Fake::default()
        .file("Source/A.cpp", &lines(30, "a"))
        .file("Source/B.cpp", &lines(30, "b"));
    let c = build(
        &fake,
        &question(
            "  Where are NPCs spawned?\nAnd why?  ",
            vec![
                passage("Source/B.cpp", 10, 12, "B::Spawn"),
                passage("Source/A.cpp", 3, 4, "A::Tick"),
            ],
        ),
    )
    .unwrap();
    assert_eq!(c.kind, TargetKind::Question);
    assert_eq!(c.title, "Where are NPCs spawned?");
    assert!(!c.truncated);
    assert!(
        c.text
            .starts_with("Question: Where are NPCs spawned?\nAnd why?\n\nExcerpts")
    );
    let b = c
        .text
        .find("// Source/B.cpp:10-12 B::Spawn (method)\n10: b10\n11: b11\n12: b12");
    let a = c
        .text
        .find("// Source/A.cpp:3-4 A::Tick (method)\n3: a3\n4: a4");
    assert!(b.is_some() && a.is_some(), "{}", c.text);
    // The ranking of the search is kept.
    assert!(b < a);
    assert!(!c.text.contains("b13"));
}

#[test]
fn a_question_uses_the_first_ten_excerpts_once_each() {
    let mut fake = Fake::default();
    let mut passages = Vec::new();
    for i in 1..=14 {
        let file = format!("Source/F{i:02}.cpp");
        fake = fake.file(&file, &lines(5, &format!("f{i}_")));
        passages.push(passage(&file, 1, 2, "X"));
        // A chunk found twice is shown once.
        if i == 1 {
            passages.push(passage(&file, 1, 2, "X"));
        }
    }
    let c = build(&fake, &question("What?", passages)).unwrap();
    assert_eq!(c.text.matches("// Source/F").count(), QUESTION_PASSAGES);
    assert!(c.text.contains("// Source/F10.cpp"));
    assert!(!c.text.contains("// Source/F11.cpp"));
    assert_eq!(c.text.matches("// Source/F01.cpp").count(), 1);
}

#[test]
fn a_question_keeps_within_the_budget_and_leaves_room_for_every_excerpt() {
    let long = "x".repeat(100);
    let big: String = (1..=2_000)
        .map(|i| format!("{long}{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let fake = Fake::default()
        .file("Source/Big.cpp", &big)
        .file("Source/Small.cpp", "small one\nsmall two");
    let c = build(
        &fake,
        &question(
            "What?",
            vec![
                passage("Source/Big.cpp", 1, 2_000, "Big"),
                passage("Source/Small.cpp", 1, 2, "Small"),
            ],
        ),
    )
    .unwrap();
    assert!(c.truncated);
    assert!(c.text.chars().count() <= CONTEXT_CHARS + 50);
    // The long first excerpt did not crowd out the second.
    assert!(
        c.text.contains("1: small one\n2: small two"),
        "{}",
        &c.text[c.text.len() - 200..]
    );
}

#[test]
fn a_question_without_readable_excerpts_or_text_is_empty() {
    let fake = Fake::default().file("Source/A.cpp", "a");
    assert_eq!(
        build(&fake, &question("What?", vec![])),
        Err(ContextError::Empty)
    );
    assert_eq!(
        build(
            &fake,
            &question("What?", vec![passage("Source/Gone.cpp", 1, 3, "X")])
        ),
        Err(ContextError::Empty)
    );
    assert_eq!(
        build(
            &fake,
            &question("  ", vec![passage("Source/A.cpp", 1, 1, "X")])
        ),
        Err(ContextError::Empty)
    );
    // A missing file is skipped, the others stay.
    let c = build(
        &fake,
        &question(
            "What?",
            vec![
                passage("Source/Gone.cpp", 1, 3, "X"),
                passage("Source/A.cpp", 1, 1, "A"),
            ],
        ),
    )
    .unwrap();
    assert!(c.text.contains("// Source/A.cpp:1-1 A (method)\n1: a"));
}

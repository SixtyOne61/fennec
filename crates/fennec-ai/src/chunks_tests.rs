use super::*;
use fennec_index::{parse_cpp, parse_csharp};

const HEADER: &str = r#"#pragma once

#include "CoreMinimal.h"
#include "Foo.generated.h"

/** An actor that respawns players. */
UCLASS(Blueprintable)
class MYGAME_API ARespawner : public AActor
{
	GENERATED_BODY()

public:
	/** Seconds before a dead player comes back. */
	UPROPERTY(EditAnywhere)
	float Delay = 3.f;

	UFUNCTION(BlueprintCallable)
	void Respawn(APlayerController* Player);

	int32 Count() const { return Pending; }

	// Clears every pending respawn.
	void Clear()
	{
		Pending = 0;
		Timers.Empty();
	}

private:
	int32 Pending = 0;
};
"#;

const SOURCE: &str = r#"#include "Respawner.h"

void ARespawner::Respawn(APlayerController* Player)
{
	if (!Player)
	{
		return;
	}
	Pending++;
}

void ARespawner::Tiny() {}
"#;

fn chunk<'a>(chunks: &'a [Chunk], name: &str) -> &'a Chunk {
    chunks
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no chunk {name} in {:?}", names(chunks)))
}

fn names(chunks: &[Chunk]) -> Vec<&str> {
    chunks.iter().map(|c| c.name.as_str()).collect()
}

#[test]
fn a_header_gives_a_class_chunk_and_its_commented_or_long_methods() {
    let parsed = parse_cpp(HEADER, &[]);
    let chunks = code_chunks("Source/Game/Respawner.h", HEADER, &parsed.symbols);
    // Fields, the bodyless declaration and the uncommented one-liner are
    // folded into the class.
    assert_eq!(names(&chunks), ["ARespawner", "ARespawner::Clear"]);

    let class = chunk(&chunks, "ARespawner");
    assert_eq!(
        (class.start_line, class.end_line),
        (6, 31),
        "comment and UCLASS included"
    );
    assert!(
        class
            .text
            .starts_with("class ARespawner\nSource/Game/Respawner.h\n/** An actor")
    );
    assert!(class.text.contains("float Delay = 3.f;"));
    assert!(
        class
            .text
            .contains("void Respawn(APlayerController* Player);")
    );
    assert!(
        class
            .text
            .contains("int32 Count() const { return Pending; }")
    );
    // Clear has its own chunk: only its first line stays in the class.
    assert!(class.text.contains("void Clear()\n\t…\n"));
    assert!(!class.text.contains("Timers.Empty()"));

    let clear = chunk(&chunks, "ARespawner::Clear");
    assert_eq!((clear.start_line, clear.end_line), (22, 27));
    assert!(
        clear
            .text
            .contains("// Clears every pending respawn.\n\tvoid Clear()")
    );
    assert!(clear.text.contains("Timers.Empty();"));
    assert_eq!(clear.kind, "method");
}

#[test]
fn a_source_file_gives_its_definitions_with_bodies() {
    let parsed = parse_cpp(SOURCE, &[]);
    let chunks = code_chunks("Source/Game/Respawner.cpp", SOURCE, &parsed.symbols);
    assert_eq!(
        names(&chunks),
        ["ARespawner::Respawn"],
        "a one-line body without comment is left out"
    );
    let c = &chunks[0];
    assert_eq!((c.start_line, c.end_line), (3, 10));
    assert!(c.text.ends_with("Pending++;\n}"));
}

#[test]
fn csharp_classes_and_members() {
    let src = r#"namespace Tools;

/// Builds the game.
[Serializable]
public class Builder
{
    public int Jobs { get; set; }

    public void Run(string target)
    {
        Console.WriteLine(target);
    }
}
"#;
    let parsed = parse_csharp(src);
    let chunks = code_chunks("Tools/Builder.cs", src, &parsed.symbols);
    assert_eq!(names(&chunks), ["Tools.Builder", "Tools.Builder.Run"]);
    let class = chunk(&chunks, "Tools.Builder");
    assert_eq!(class.start_line, 3, "doc comment and attribute included");
    assert!(class.text.contains("public int Jobs { get; set; }"));
    assert!(class.text.contains("public void Run(string target)\n\t…"));
}

#[test]
fn text_files_are_cut_into_overlapping_windows() {
    assert!(is_text_file("Config/DefaultGame.ini") && is_text_file("Game.uproject"));
    assert!(is_text_file("README.MD") && !is_text_file("Source/A.cpp"));
    let ini: String = (1..=75).map(|i| format!("Key{i}=Value{i}\n")).collect();
    let chunks = text_chunks("Config/DefaultGame.ini", &ini);
    let ranges: Vec<_> = chunks.iter().map(|c| (c.start_line, c.end_line)).collect();
    assert_eq!(ranges, [(1, 40), (31, 70), (61, 75)]);
    assert_eq!(chunks[0].name, "DefaultGame.ini");
    assert_eq!(chunks[0].kind, WINDOW_KIND);
    assert!(
        chunks[0]
            .text
            .starts_with("Config/DefaultGame.ini\nKey1=Value1\n")
    );
    assert!(text_chunks("empty.txt", "\n\n  \n").is_empty());
}

#[test]
fn long_chunks_are_capped_at_a_line() {
    let body: String = (0..400)
        .map(|i| format!("\tCall{i}(Argument, Other);\n"))
        .collect();
    let src = format!("void Big()\n{{\n{body}}}\n");
    let parsed = parse_cpp(&src, &[]);
    let chunks = code_chunks("Big.cpp", &src, &parsed.symbols);
    let t = &chunks[0].text;
    assert!(
        t.chars().count() <= MAX_CHUNK_CHARS,
        "{}",
        t.chars().count()
    );
    assert!(t.ends_with(");\n…"), "cut at a line end");
}

#[test]
fn prompts_and_hashes() {
    assert_eq!(
        query_prompt("respawn the player"),
        "task: code retrieval | query: respawn the player"
    );
    let parsed = parse_cpp(SOURCE, &[]);
    let a = code_chunks("A.cpp", SOURCE, &parsed.symbols);
    assert!(
        a[0].document()
            .starts_with("title: none | text: method ARespawner::Respawn\nA.cpp\n")
    );
    let b = code_chunks("A.cpp", SOURCE, &parsed.symbols);
    assert_eq!(a[0].hash(), b[0].hash());
    let moved = SOURCE.replace("Pending++;", "Pending += 2;");
    let c = code_chunks("A.cpp", &moved, &parse_cpp(&moved, &[]).symbols);
    assert_ne!(a[0].hash(), c[0].hash());
}

#[test]
fn stale_symbols_past_the_end_are_ignored() {
    let parsed = parse_cpp(SOURCE, &[]);
    let short = "void X();\n";
    // Symbols of an older version of the file: lines past its end.
    assert!(code_chunks("A.cpp", short, &parsed.symbols).is_empty());
}

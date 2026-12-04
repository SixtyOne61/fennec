//! Unreal macro masking (ADR-0007).
//!
//! tree-sitter does not run the preprocessor, so `class MYGAME_API AFoo`,
//! `UCLASS(...)` or `GENERATED_BODY()` would make the C++ grammar produce
//! error nodes. [`mask`] replaces them with spaces before parsing. Line
//! breaks are kept and every other byte of a masked span becomes one space,
//! so byte offsets, lines and columns of the result are those of the source.

/// Macros that take an argument list (also masked without one).
const WITH_ARGS: &[&str] = &[
    "UCLASS",
    "USTRUCT",
    "UENUM",
    "UINTERFACE",
    "UFUNCTION",
    "UPROPERTY",
    "UDELEGATE",
    "UPARAM",
    "UMETA",
    "GENERATED_BODY",
    "GENERATED_UCLASS_BODY",
    "GENERATED_USTRUCT_BODY",
    "GENERATED_IINTERFACE_BODY",
    "GENERATED_UINTERFACE_BODY",
];

/// Qualifiers the grammar does not know.
const BARE: &[&str] = &["FORCEINLINE", "FORCEINLINE_DEBUGGABLE", "FORCENOINLINE"];

/// Prefixes of raw string literals (`R"(...)"`).
const RAW_PREFIXES: &[&[u8]] = &[b"R", b"LR", b"uR", b"UR", b"u8R"];

/// Replaces the Unreal macros of `source` with spaces: `*_API` module
/// export macros, the reflection macros with their arguments, the
/// `GENERATED_*BODY` macros and `FORCEINLINE`-style qualifiers, plus the
/// names in `extra_macros` (with their argument list, when they have one).
///
/// Comments, string and character literals and preprocessor lines are left
/// alone, so a `#define MYGAME_API` still indexes as a macro.
pub fn mask(source: &str, extra_macros: &[String]) -> String {
    let src = source.as_bytes();
    let mut out = src.to_vec();
    let n = src.len();
    let mut i = 0;
    // Only whitespace since the last line break: a `#` here starts a directive.
    let mut line_start = true;
    while i < n {
        let b = src[i];
        match b {
            b'\n' => {
                line_start = true;
                i += 1;
            }
            b' ' | b'\t' | b'\r' => i += 1,
            b'#' if line_start => i = skip_directive(src, i),
            b'/' if src.get(i + 1) == Some(&b'/') => i = skip_line_comment(src, i),
            b'/' if src.get(i + 1) == Some(&b'*') => i = skip_block_comment(src, i),
            b'"' => {
                line_start = false;
                i = skip_quoted(src, i, b'"');
            }
            b'\'' => {
                line_start = false;
                // `1'000'000`: a digit separator, not a character literal.
                i = if is_digit_separator(src, i) {
                    i + 1
                } else {
                    skip_quoted(src, i, b'\'')
                };
            }
            _ if is_ident(b) => {
                line_start = false;
                let start = i;
                while i < n && is_ident(src[i]) {
                    i += 1;
                }
                let word = &src[start..i];
                if src.get(i) == Some(&b'"') && RAW_PREFIXES.contains(&word) {
                    i = skip_raw_string(src, i);
                } else if is_export_macro(word) || BARE.iter().any(|m| m.as_bytes() == word) {
                    blank(&mut out, start, i);
                } else if is_macro_with_args(word, extra_macros) {
                    blank(&mut out, start, i);
                    let mut j = i;
                    while j < n && src[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if src.get(j) == Some(&b'(')
                        && let Some(close) = matching_paren(src, j)
                    {
                        blank(&mut out, j, close + 1);
                        i = close + 1;
                    }
                }
            }
            _ => {
                line_start = false;
                i += 1;
            }
        }
    }
    // Only whole ASCII bytes and complete spans were replaced.
    String::from_utf8(out).unwrap_or_else(|_| source.to_string())
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// `MYGAME_API`: upper case, digits and underscores, ending in `_API`.
fn is_export_macro(word: &[u8]) -> bool {
    word.len() > 4
        && word.ends_with(b"_API")
        && word
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_')
}

fn is_macro_with_args(word: &[u8], extra: &[String]) -> bool {
    WITH_ARGS.iter().any(|m| m.as_bytes() == word) || extra.iter().any(|m| m.as_bytes() == word)
}

/// Whether the quote at `i` is a digit separator (`1'000`) and not the start
/// of a character literal (`u'a'`): it follows a number and precedes a digit.
fn is_digit_separator(src: &[u8], i: usize) -> bool {
    if !src.get(i + 1).is_some_and(u8::is_ascii_hexdigit) {
        return false;
    }
    let mut start = i;
    while start > 0 && is_ident(src[start - 1]) {
        start -= 1;
    }
    start < i && src[start].is_ascii_digit()
}

/// Replaces `src[from..to]` with spaces, keeping line breaks.
fn blank(out: &mut [u8], from: usize, to: usize) {
    for b in &mut out[from..to] {
        if *b != b'\n' && *b != b'\r' {
            *b = b' ';
        }
    }
}

/// End of a preprocessor line (the index of its line break), following
/// backslash continuations.
fn skip_directive(src: &[u8], mut i: usize) -> usize {
    while i < src.len() {
        match src[i] {
            b'\\' if matches!(src.get(i + 1), Some(b'\n' | b'\r')) => {
                // Over the continuation, including a CRLF.
                i += 2;
                if src[i - 1] == b'\r' && src.get(i) == Some(&b'\n') {
                    i += 1;
                }
            }
            b'\n' => return i,
            _ => i += 1,
        }
    }
    i
}

fn skip_line_comment(src: &[u8], mut i: usize) -> usize {
    while i < src.len() && src[i] != b'\n' {
        i += 1;
    }
    i
}

fn skip_block_comment(src: &[u8], i: usize) -> usize {
    let mut j = i + 2;
    while j + 1 < src.len() {
        if src[j] == b'*' && src[j + 1] == b'/' {
            return j + 2;
        }
        j += 1;
    }
    src.len()
}

/// End of the string or character literal opened at `i`. An unterminated
/// literal ends at its line.
fn skip_quoted(src: &[u8], i: usize, quote: u8) -> usize {
    let mut j = i + 1;
    while j < src.len() {
        match src[j] {
            b'\\' => j += 2,
            b'\n' => return j,
            c if c == quote => return j + 1,
            _ => j += 1,
        }
    }
    src.len()
}

/// End of the raw string whose opening quote is at `i`.
fn skip_raw_string(src: &[u8], i: usize) -> usize {
    let Some(open) = src[i + 1..].iter().take(17).position(|&b| b == b'(') else {
        return skip_quoted(src, i, b'"');
    };
    let delimiter = &src[i + 1..i + 1 + open];
    let mut closing = Vec::with_capacity(delimiter.len() + 2);
    closing.push(b')');
    closing.extend_from_slice(delimiter);
    closing.push(b'"');
    let body = i + 2 + open;
    src[body..]
        .windows(closing.len())
        .position(|w| w == closing.as_slice())
        .map_or(src.len(), |p| body + p + closing.len())
}

/// Index of the `)` matching the `(` at `open`, skipping literals and
/// comments. `None` when it never closes.
fn matching_paren(src: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    while i < src.len() {
        match src[i] {
            b'(' => {
                depth += 1;
                i += 1;
            }
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
                i += 1;
            }
            b'"' => i = skip_quoted(src, i, b'"'),
            b'\'' => {
                i = if is_digit_separator(src, i) {
                    i + 1
                } else {
                    skip_quoted(src, i, b'\'')
                };
            }
            b'/' if src.get(i + 1) == Some(&b'/') => i = skip_line_comment(src, i),
            b'/' if src.get(i + 1) == Some(&b'*') => i = skip_block_comment(src, i),
            _ => i += 1,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str) -> String {
        run_with(source, &[])
    }

    /// Masks and checks the invariants every case must keep: same length,
    /// same line breaks at the same offsets.
    fn run_with(source: &str, extra: &[&str]) -> String {
        let extra: Vec<String> = extra.iter().map(|s| (*s).to_string()).collect();
        let masked = mask(source, &extra);
        assert_eq!(masked.len(), source.len(), "length changed");
        let breaks = |s: &str| {
            s.bytes()
                .enumerate()
                .filter(|(_, b)| *b == b'\n' || *b == b'\r')
                .collect::<Vec<_>>()
        };
        assert_eq!(breaks(&masked), breaks(source), "line breaks moved");
        masked
    }

    /// Whitespace collapsed, to compare what remains.
    fn squeeze(s: &str) -> String {
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    // Excerpt of Bastion `CB_EnemyDefinition.h`.
    const BASTION_DATA_ASSET: &str = "\
#include \"CB_EnemyDefinition.generated.h\"

/** Design data for one enemy type. */
UCLASS(BlueprintType)
class BASTION_API UCB_EnemyDefinition : public UPrimaryDataAsset
{
	GENERATED_BODY()

public:
	UPROPERTY(EditDefaultsOnly, BlueprintReadOnly, Category = \"Attributes\", meta = (ClampMin = \"0.0\"))
	float MaxHealth = 0.f;

	/** Identity and classification, for example Enemy.Archetype.Grunt. */
	UPROPERTY(EditDefaultsOnly, BlueprintReadOnly, Category = \"Tags\")
	FGameplayTagContainer EnemyTags;
};
";

    #[test]
    fn masks_uclass_api_generated_body_and_uproperty() {
        let m = run(BASTION_DATA_ASSET);
        assert_eq!(
            squeeze(&m),
            "#include \"CB_EnemyDefinition.generated.h\" /** Design data for one enemy type. */ \
             class UCB_EnemyDefinition : public UPrimaryDataAsset { public: \
             float MaxHealth = 0.f; \
             /** Identity and classification, for example Enemy.Archetype.Grunt. */ \
             FGameplayTagContainer EnemyTags; };"
        );
    }

    #[test]
    fn columns_of_what_remains_do_not_move() {
        let m = run(BASTION_DATA_ASSET);
        let find = |s: &str, needle: &str| s.find(needle).unwrap();
        for needle in [
            "UCB_EnemyDefinition",
            "MaxHealth",
            "EnemyTags",
            "UPrimaryDataAsset",
        ] {
            assert_eq!(
                find(&m, needle),
                find(BASTION_DATA_ASSET, needle),
                "{needle}"
            );
        }
    }

    // Excerpt of SpaceL `SpaceLArenaTypes.h`: accents, an apostrophe in a string.
    #[test]
    fn masks_ustruct_with_accents_and_apostrophes_in_strings() {
        let src = "\
USTRUCT(BlueprintType)
struct SPACEL_API FSpaceLArenaParams
{
	GENERATED_BODY()

	/** Côté du cube de l'Arène, en voxels de vaisseau. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = \"Zones d'apparition\", meta = (ClampMin = \"1\"))
	int32 SpawnZoneSize = 10;
};
";
        let m = run(src);
        assert_eq!(
            squeeze(&m),
            "struct FSpaceLArenaParams { /** Côté du cube de l'Arène, en voxels de vaisseau. */ \
             int32 SpawnZoneSize = 10; };"
        );
        assert!(!m.contains("Zones"));
    }

    #[test]
    fn masks_uenum_and_umeta_on_values() {
        let src = "\
UENUM(BlueprintType)
enum class EFoo : uint8
{
	None UMETA(DisplayName = \"None (default)\"),
	Big UMETA(DisplayName = \"Big\", Hidden),
};
";
        assert_eq!(
            squeeze(&run(src)),
            "enum class EFoo : uint8 { None , Big , };"
        );
    }

    #[test]
    fn masks_ufunction_with_nested_parentheses_over_several_lines() {
        let src = "\
	UFUNCTION(BlueprintCallable, Category = \"X\",
		meta = (AdvancedDisplay = \"2\", Keywords = \"a (b) c\"))
	virtual void PostAttribute(const FGameplayAttribute& Attribute) override;
";
        assert_eq!(
            squeeze(&run(src)),
            "virtual void PostAttribute(const FGameplayAttribute& Attribute) override;"
        );
    }

    #[test]
    fn masks_every_generated_body_variant_and_uinterface() {
        for body in [
            "GENERATED_BODY()",
            "GENERATED_UCLASS_BODY()",
            "GENERATED_USTRUCT_BODY()",
            "GENERATED_IINTERFACE_BODY()",
            "GENERATED_UINTERFACE_BODY()",
        ] {
            let src = format!("class A {{ {body} int x; }};");
            assert_eq!(squeeze(&run(&src)), "class A { int x; };", "{body}");
        }
        assert_eq!(
            squeeze(&run(
                "UINTERFACE(MinimalAPI)\nclass UFoo : public UInterface {};"
            )),
            "class UFoo : public UInterface {};"
        );
    }

    #[test]
    fn masks_forceinline_and_udelegate_and_uparam() {
        let src = "FORCEINLINE int Get() const { return 1; }\nFORCENOINLINE void F();\nFORCEINLINE_DEBUGGABLE void G();\nvoid H(UPARAM(ref) int& v);";
        assert_eq!(
            squeeze(&run(src)),
            "int Get() const { return 1; } void F(); void G(); void H( int& v);"
        );
    }

    #[test]
    fn leaves_macro_like_names_that_are_not_the_macros() {
        let src = "int MYUCLASS; int UCLASSY; int UPROPERTY_X; int ABC_APIX; int lower_API; int mixed_Case_API; int _API; int API;";
        assert_eq!(run(src), src);
    }

    #[test]
    fn masks_an_api_macro_made_of_digits_and_underscores() {
        assert_eq!(
            squeeze(&run("class MY_GAME2_API AFoo {};")),
            "class AFoo {};"
        );
    }

    #[test]
    fn leaves_comments_strings_and_directives_alone() {
        let src = "\
// UPROPERTY(Foo) in a comment, and BASTION_API
/* UCLASS(Bar)
   GENERATED_BODY() */
const char* s = \"UCLASS() GENERATED_BODY() BASTION_API\";
char c = '(';
#define BASTION_API __declspec(dllexport)
#define CB_ACCESSORS(Name) \\
	UPROPERTY(Name) \\
	GENERATED_BODY()
int x;
";
        assert_eq!(run(src), src);
    }

    #[test]
    fn a_character_literal_with_a_parenthesis_does_not_unbalance_arguments() {
        let src = "UPROPERTY(meta = (Delimiter = ')')) int x;";
        assert_eq!(squeeze(&run(src)), "int x;");
    }

    #[test]
    fn skips_raw_strings_and_digit_separators() {
        let src = "auto a = R\"x(UCLASS() )\" )x\"; int n = 1'000'000; UPROPERTY() int y;";
        let m = run(src);
        assert!(m.contains("UCLASS() )\" )x\""), "{m}");
        assert!(m.ends_with("int y;"), "{m}");
        assert!(!m.contains("UPROPERTY"));
    }

    #[test]
    fn extra_macros_are_masked_with_and_without_arguments() {
        let m = run_with(
            "MYMACRO(a, b(c)) int x;\nCUSTOM_EXPORT class A {};\nMYMACRO\nint z;",
            &["MYMACRO", "CUSTOM_EXPORT"],
        );
        assert_eq!(squeeze(&m), "int x; class A {}; int z;");
    }

    #[test]
    fn an_unclosed_argument_list_leaves_the_rest_of_the_file_alone() {
        let m = run("UPROPERTY(Foo\nint x;\n");
        assert_eq!(squeeze(&m), "(Foo int x;");
    }

    #[test]
    fn handles_crlf_line_endings() {
        let src = "UCLASS()\r\nclass BASTION_API A\r\n{\r\n\tGENERATED_BODY()\r\n};\r\n";
        let m = run(src);
        assert_eq!(squeeze(&m), "class A { };");
    }

    #[test]
    fn nothing_to_mask_returns_the_source_unchanged() {
        let src = "namespace N { class A { int f(); }; }\n";
        assert_eq!(run(src), src);
        assert_eq!(run(""), "");
    }
}

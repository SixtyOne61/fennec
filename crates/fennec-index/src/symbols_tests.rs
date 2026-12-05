use super::*;

/// `kind qualified_name line d|-`, one per symbol, in file order.
fn list(src: &str) -> Vec<String> {
    parse_cpp(src, &[])
        .symbols
        .iter()
        .map(|s| {
            format!(
                "{} {} {} {}",
                s.kind.as_str(),
                s.qualified_name,
                s.line,
                if s.is_definition { "d" } else { "-" }
            )
        })
        .collect()
}

fn find(src: &str, qualified: &str) -> Symbol {
    parse_cpp(src, &[])
        .symbols
        .into_iter()
        .find(|s| s.qualified_name == qualified)
        .unwrap_or_else(|| panic!("no symbol {qualified}"))
}

// Bastion `CB_AttributeSet.h`, shortened.
const ATTRIBUTE_SET_H: &str = r#"#pragma once

#include "CoreMinimal.h"
#include "AttributeSet.h"
#include "CB_AttributeSet.generated.h"

#define CB_ATTRIBUTE_ACCESSORS(PropertyName) \
	GAMEPLAYATTRIBUTE_PROPERTY_GETTER(UCB_AttributeSet, PropertyName)

UCLASS(Config = Game)
class BASTION_API UCB_AttributeSet : public UAttributeSet
{
	GENERATED_BODY()

public:
	UPROPERTY(BlueprintReadOnly, Category = "Attributes", ReplicatedUsing = OnRep_Health)
	FGameplayAttributeData Health;
	CB_ATTRIBUTE_ACCESSORS(Health)

	UPROPERTY(EditDefaultsOnly, Config, Category = "Combat", meta = (ClampMin = "1.0"))
	float ArmorConstant = 100.f;

	virtual void PreAttributeChange(const FGameplayAttribute& Attribute, float& NewValue) override;

protected:
	UFUNCTION()
	void OnRep_Health(const FGameplayAttributeData& OldValue);
};
"#;

// Bastion `CB_AttributeSet.cpp`, shortened.
const ATTRIBUTE_SET_CPP: &str = r#"#include "GAS/Attributes/CB_AttributeSet.h"

#include "Net/UnrealNetwork.h"

void UCB_AttributeSet::PreAttributeChange(const FGameplayAttribute& Attribute, float& NewValue)
{
	Super::PreAttributeChange(Attribute, NewValue);
	const float Max = GetMaxHealth();
}

void UCB_AttributeSet::OnRep_Health(const FGameplayAttributeData& OldValue)
{
	GAMEPLAYATTRIBUTE_REPNOTIFY(UCB_AttributeSet, Health, OldValue);
}
"#;

#[test]
fn an_unreal_class_gets_its_members_and_loses_the_macros() {
    assert_eq!(
        list(ATTRIBUTE_SET_H),
        [
            "macro CB_ATTRIBUTE_ACCESSORS 7 d",
            "class UCB_AttributeSet 11 d",
            "field UCB_AttributeSet::Health 17 d",
            "field UCB_AttributeSet::ArmorConstant 21 d",
            "method UCB_AttributeSet::PreAttributeChange 23 -",
            "method UCB_AttributeSet::OnRep_Health 27 -",
        ]
    );
}

#[test]
fn a_header_lists_its_includes() {
    let f = parse_cpp(ATTRIBUTE_SET_H, &[]);
    let inc: Vec<_> = f
        .includes
        .iter()
        .map(|i| (i.path.as_str(), i.line, i.system))
        .collect();
    assert_eq!(
        inc,
        [
            ("CoreMinimal.h", 3, false),
            ("AttributeSet.h", 4, false),
            ("CB_AttributeSet.generated.h", 5, false),
        ]
    );
}

#[test]
fn system_includes_are_flagged() {
    let f = parse_cpp(
        "#include <vector>\n#include \"a/b.h\"\n#include MACRO\n",
        &[],
    );
    assert_eq!(f.includes.len(), 2);
    assert!(f.includes[0].system && f.includes[0].path == "vector");
    assert!(!f.includes[1].system && f.includes[1].path == "a/b.h");
}

#[test]
fn out_of_class_definitions_link_to_the_class() {
    assert_eq!(
        list(ATTRIBUTE_SET_CPP),
        [
            "method UCB_AttributeSet::PreAttributeChange 5 d",
            "method UCB_AttributeSet::OnRep_Health 11 d",
        ]
    );
    let def = find(ATTRIBUTE_SET_CPP, "UCB_AttributeSet::OnRep_Health");
    assert_eq!(def.name, "OnRep_Health");
    assert_eq!(def.container, "UCB_AttributeSet");
    assert!(def.is_definition);
    let decl = find(ATTRIBUTE_SET_H, "UCB_AttributeSet::OnRep_Health");
    assert!(!decl.is_definition);
    assert_eq!(decl.qualified_name, def.qualified_name);
}

#[test]
fn the_position_is_the_one_of_the_name() {
    let s = find(ATTRIBUTE_SET_H, "UCB_AttributeSet::OnRep_Health");
    assert_eq!(s.line, 27);
    let line = ATTRIBUTE_SET_H.lines().nth(26).unwrap();
    assert_eq!(&line[s.column as usize..][..12], "OnRep_Health");
}

// SpaceL `SpaceLArenaTypes.h`, shortened: accents, apostrophes in strings.
#[test]
fn a_ustruct_with_accents_and_apostrophes_in_its_metadata() {
    let src = r#"// SpaceL — description de l'Arène.

#pragma once

USTRUCT(BlueprintType)
struct SPACEL_API FSpaceLArenaParams
{
	GENERATED_BODY()

	/** Côté du cube de l'Arène, en voxels de vaisseau. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Arène", meta = (ClampMin = "30"))
	int32 ArenaSizeInShipVoxels = 600;

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Zones d'apparition", meta = (ClampMin = "1"))
	int32 SpawnZoneSize = 10;
};

UENUM(BlueprintType)
enum class ESpaceLCell : uint8
{
	Empty UMETA(DisplayName = "Vide"),
	Asteroid UMETA(DisplayName = "Astéroïde"),
};
"#;
    assert_eq!(
        list(src),
        [
            "struct FSpaceLArenaParams 6 d",
            "field FSpaceLArenaParams::ArenaSizeInShipVoxels 12 d",
            "field FSpaceLArenaParams::SpawnZoneSize 15 d",
            "enum ESpaceLCell 19 d",
            "enum_value ESpaceLCell::Empty 21 d",
            "enum_value ESpaceLCell::Asteroid 22 d",
        ]
    );
}

#[test]
fn macros_that_declare_types_and_names() {
    let src = "\
DECLARE_LOG_CATEGORY_EXTERN(LogBastion, Log, All);
DECLARE_MULTICAST_DELEGATE_TwoParams(FCBOnEnemyLeaked, ACB_EnemyCharacter* /*Enemy*/, float /*LeakValue*/);
DECLARE_DYNAMIC_MULTICAST_DELEGATE_OneParam(FOnHit, float, Damage);
namespace CB_GameplayTags
{
	BASTION_API UE_DECLARE_GAMEPLAY_TAG_EXTERN(State_Dead);
}
";
    assert_eq!(
        list(src),
        [
            "typedef LogBastion 1 d",
            "typedef FCBOnEnemyLeaked 2 d",
            "typedef FOnHit 3 d",
            "namespace CB_GameplayTags 4 d",
            "typedef CB_GameplayTags::State_Dead 6 d",
        ]
    );
}

#[test]
fn other_macro_calls_are_not_symbols() {
    let src = "DOREPLIFETIME(AFoo, Bar);\nIMPLEMENT_MODULE(FDefaultGameModuleImpl, Bastion);\nUE_LOG(LogTemp, Log, TEXT(\"x\"));\n";
    assert_eq!(list(src), Vec::<String>::new());
}

#[test]
fn namespaces_nest_and_qualify_their_members() {
    let src = "\
namespace A::B {
	class C { void f(); };
	void g();
}
namespace D { namespace E { struct F {}; } }
namespace { void hidden(); }
";
    assert_eq!(
        list(src),
        [
            "namespace A::B 1 d",
            "class A::B::C 2 d",
            "method A::B::C::f 2 -",
            "function A::B::g 3 -",
            "namespace D 5 d",
            "namespace D::E 5 d",
            "struct D::E::F 5 d",
            "function hidden 6 -",
        ]
    );
    let ab = find(src, "A::B");
    assert_eq!((ab.name.as_str(), ab.container.as_str()), ("B", "A"));
}

#[test]
fn constructors_destructors_and_operators() {
    let src = "\
class AFoo {
public:
	AFoo();
	virtual ~AFoo();
	bool operator==(const AFoo& o) const;
	AFoo& operator=(AFoo&&) = default;
};
AFoo::AFoo() : x(1) {}
AFoo::~AFoo() {}
bool AFoo::operator==(const AFoo& o) const { return true; }
";
    assert_eq!(
        list(src),
        [
            "class AFoo 1 d",
            "method AFoo::AFoo 3 -",
            "method AFoo::~AFoo 4 -",
            "method AFoo::operator== 5 -",
            "method AFoo::operator= 6 d",
            "method AFoo::AFoo 8 d",
            "method AFoo::~AFoo 9 d",
            "method AFoo::operator== 10 d",
        ]
    );
}

#[test]
fn templates_lose_their_arguments_in_names() {
    let src = "\
template<typename T> class TBox { public: T Get() const; T v; };
template<typename T> T TBox<T>::Get() const { return v; }
template<> class TBox<int> {};
template<typename T> void Free(T t) {}
";
    assert_eq!(
        list(src),
        [
            "class TBox 1 d",
            "method TBox::Get 1 -",
            "field TBox::v 1 d",
            "method TBox::Get 2 d",
            "class TBox 3 d",
            "function Free 4 d",
        ]
    );
}

#[test]
fn typedefs_usings_enums_and_unions() {
    let src = "\
typedef unsigned long ULong;
typedef void (*Callback)(int);
using Foo = int;
typedef struct { int a; } Plain;
union U { int i; float f; };
enum Old { A, B = 2 };
enum class New : int { X };
";
    assert_eq!(
        list(src),
        [
            "typedef ULong 1 d",
            "typedef Callback 2 d",
            "typedef Foo 3 d",
            "typedef Plain 4 d",
            "union U 5 d",
            "field U::i 5 d",
            "field U::f 5 d",
            "enum Old 6 d",
            "enum_value Old::A 6 d",
            "enum_value Old::B 6 d",
            "enum New 7 d",
            "enum_value New::X 7 d",
        ]
    );
}

#[test]
fn nested_types_and_members_keep_their_container() {
    let src = "\
class Outer {
public:
	enum class Mode { On, Off };
	struct Inner { int z; };
	static int Count;
	void (*Hook)(int);
	int a, *b;
};
";
    assert_eq!(
        list(src),
        [
            "class Outer 1 d",
            "enum Outer::Mode 3 d",
            "enum_value Outer::Mode::On 3 d",
            "enum_value Outer::Mode::Off 3 d",
            "struct Outer::Inner 4 d",
            "field Outer::Inner::z 4 d",
            "field Outer::Count 5 d",
            "field Outer::Hook 6 d",
            "field Outer::a 7 d",
            "field Outer::b 7 d",
        ]
    );
}

#[test]
fn forward_declarations_variables_and_locals_are_not_symbols() {
    let src = "\
class AFwd;
struct SFwd;
struct S* gPtr;
int gCounter = 0;
void Run() { int local = 1; struct L { int q; } l; }
";
    assert_eq!(list(src), ["function Run 5 d"]);
}

#[test]
fn free_functions_with_pointer_and_reference_returns() {
    let src = "int* P(int);\nconst Foo& R();\nvoid Q(void (*cb)(int));\n";
    assert_eq!(
        list(src),
        ["function P 1 -", "function R 2 -", "function Q 3 -"]
    );
}

#[test]
fn extern_c_blocks_and_conditional_compilation_are_walked() {
    let src = "\
extern \"C\" { void c_api(); }
#if WITH_EDITOR
#include \"Editor.h\"
void EditorOnly();
#endif
";
    let f = parse_cpp(src, &[]);
    assert_eq!(f.includes.len(), 1);
    assert_eq!(f.includes[0].line, 3);
    assert_eq!(list(src), ["function c_api 1 -", "function EditorOnly 4 -"]);
}

#[test]
fn a_syntax_error_loses_only_what_is_around_it() {
    let src = "\
class A { void ok1(); };
void broken( { int ; ;
class B { void ok2(); };
";
    let names = list(src);
    assert!(names.contains(&"class A 1 d".to_string()), "{names:?}");
    assert!(
        names.contains(&"method A::ok1 1 -".to_string()),
        "{names:?}"
    );
    assert!(names.contains(&"class B 3 d".to_string()), "{names:?}");
}

#[test]
fn extra_macros_are_masked_before_parsing() {
    let src = "class MYEXPORT AFoo { CUSTOM_BODY(AFoo) int x; };\n";
    let with = parse_cpp(src, &["MYEXPORT".into(), "CUSTOM_BODY".into()]);
    let names: Vec<_> = with
        .symbols
        .iter()
        .map(|s| s.qualified_name.as_str())
        .collect();
    assert_eq!(names, ["AFoo", "AFoo::x"]);
}

#[test]
fn an_empty_or_commented_file_has_no_symbols() {
    assert_eq!(parse_cpp("", &[]), FileSymbols::default());
    assert_eq!(
        parse_cpp("// nothing\n/* here */\n", &[]),
        FileSymbols::default()
    );
}

#[test]
fn kinds_round_trip_through_their_names() {
    use SymbolKind::*;
    for k in [
        Class, Struct, Union, Enum, EnumValue, Namespace, Function, Method, Field, Typedef, Macro,
    ] {
        assert_eq!(SymbolKind::parse(k.as_str()), Some(k));
    }
    assert_eq!(SymbolKind::parse("nope"), None);
}

#[test]
fn a_symbol_knows_where_its_declaration_ends() {
    let src = "namespace N {\n\
               template <typename T>\n\
               T Twice(T x)\n\
               {\n\
               \treturn x * 2;\n\
               }\n\
               \n\
               UCLASS()\n\
               class MYGAME_API AFoo : public AActor\n\
               {\n\
               \tGENERATED_BODY()\n\
               public:\n\
               \tvoid Tick(float Dt) override;\n\
               \tint Count = 0;\n\
               };\n\
               }\n\
               void N::AFoo::Tick(float Dt)\n\
               {\n\
               \tCount++;\n\
               }\n";
    let end = |q: &str| {
        let s = find(src, q);
        (s.line, s.end_line)
    };
    assert_eq!(end("N::Twice"), (3, 6), "template included, up to the body");
    assert_eq!(end("N::AFoo"), (9, 15));
    assert_eq!(end("N::AFoo::Tick"), (13, 13), "declaration in the class");
    assert_eq!(end("N::AFoo::Count"), (14, 14));
    let defs: Vec<_> = parse_cpp(src, &[])
        .symbols
        .into_iter()
        .filter(|s| s.qualified_name == "N::AFoo::Tick" && s.is_definition)
        .map(|s| (s.line, s.end_line))
        .collect();
    assert_eq!(defs, [(17, 20)]);
}

#[test]
fn a_kind_is_sent_to_the_window_under_its_stored_name() {
    for name in [
        "class",
        "struct",
        "union",
        "enum",
        "enum_value",
        "namespace",
        "function",
        "method",
        "field",
        "interface",
        "property",
        "typedef",
        "macro",
    ] {
        let kind = SymbolKind::parse(name).unwrap();
        assert_eq!(kind.as_str(), name);
        assert_eq!(serde_json::to_value(kind).unwrap(), name);
    }
}

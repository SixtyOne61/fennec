use super::*;

/// Finds the declaration for the use marked `‸` just before the name in
/// `src` (the marker is removed). Returns `(line, column)` or `None`.
fn resolve(src: &str, csharp: bool) -> Option<(u32, u32)> {
    let marker = src.find('‸').expect("a ‸ marker");
    let clean = src.replacen('‸', "", 1);
    let before = &src[..marker];
    let line = before.matches('\n').count() as u32 + 1;
    let column = before.rsplit('\n').next().unwrap().chars().count() as u32;
    let rest = &clean[marker..];
    let name: String = rest
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    local_declaration(&clean, csharp, &name, line, column, &[]).map(|d| (d.line, d.column))
}

fn cpp(src: &str) -> Option<(u32, u32)> {
    resolve(src, false)
}

fn cs(src: &str) -> Option<(u32, u32)> {
    resolve(src, true)
}

#[test]
fn a_cpp_local_goes_to_its_declaration() {
    let src = "void F()\n{\n\tint Count = 0;\n\tCount++;\n\treturn ‸Count;\n}\n";
    assert_eq!(cpp(src), Some((3, 5)));
}

#[test]
fn a_cpp_parameter_goes_to_the_parameter() {
    let src = "void AFoo::Bar(const FString& Name, int* Out)\n{\n\tUse(‸Name);\n\t*‸Out = 1;\n}\n";
    assert_eq!(cpp(src), Some((1, 30)));
    let src = "void AFoo::Bar(const FString& Name, int* Out)\n{\n\t*‸Out = 1;\n}\n";
    assert_eq!(cpp(src), Some((1, 41)));
}

#[test]
fn the_closest_shadowing_declaration_wins() {
    let src = "void F(int X)\n{\n\t{\n\t\tint X = 2;\n\t\tUse(‸X);\n\t}\n}\n";
    assert_eq!(cpp(src), Some((4, 6)));
    let src = "void F(int X)\n{\n\t{\n\t\tint X = 2;\n\t}\n\tUse(‸X);\n}\n";
    assert_eq!(cpp(src), Some((1, 11)));
}

#[test]
fn a_cpp_declaration_is_not_visible_before_it_or_after_its_block() {
    let src = "void F()\n{\n\tUse(‸Late);\n\tint Late = 0;\n}\n";
    assert_eq!(cpp(src), None);
    let src = "void F()\n{\n\t{\n\t\tint Inner = 0;\n\t}\n\tUse(‸Inner);\n}\n";
    assert_eq!(cpp(src), None);
}

#[test]
fn cpp_loop_variables_and_pointers() {
    let src = "void F()\n{\n\tfor (int i = 0; i < 3; ++i)\n\t{\n\t\tUse(‸i);\n\t}\n}\n";
    assert_eq!(cpp(src), Some((3, 10)));
    let src =
        "void F(TArray<int>& Xs)\n{\n\tfor (const auto& Item : Xs)\n\t{\n\t\tUse(‸Item);\n\t}\n}\n";
    assert_eq!(cpp(src), Some((3, 18)));
    let src = "void F()\n{\n\tAFoo* Actor = nullptr, *Other = nullptr;\n\tUse(‸Other);\n}\n";
    assert_eq!(cpp(src), Some((3, 25)));
}

#[test]
fn a_cpp_lambda_parameter_and_unreal_macros() {
    let src = "void F()\n{\n\tauto L = [](int Value) { return ‸Value; };\n}\n";
    assert_eq!(cpp(src), Some((3, 17)));
    let src = "UCLASS()\nclass MYGAME_API AFoo : public AActor\n{\n\tGENERATED_BODY()\n\tvoid Bar(int Amount) { Use(‸Amount); }\n};\n";
    assert_eq!(cpp(src), Some((5, 14)));
}

#[test]
fn a_cpp_member_or_scoped_name_is_not_a_local() {
    let src = "void F(int Count)\n{\n\tThis->‸Count = 1;\n}\n";
    assert_eq!(cpp(src), None);
    let src = "void F(int Count)\n{\n\tother.‸Count = 1;\n}\n";
    assert_eq!(cpp(src), None);
    let src = "void F(int Count)\n{\n\tAFoo::‸Count = 1;\n}\n";
    assert_eq!(cpp(src), None);
}

#[test]
fn a_cpp_global_or_member_is_not_a_local() {
    let src = "int Global = 0;\nvoid F()\n{\n\tUse(‸Global);\n}\n";
    assert_eq!(cpp(src), None);
    let src = "class A\n{\n\tint Field;\n\tvoid F() { Use(‸Field); }\n};\n";
    assert_eq!(cpp(src), None);
}

#[test]
fn clicking_the_declaration_itself_is_left_to_the_index() {
    let src = "void F()\n{\n\tint ‸Count = 0;\n}\n";
    assert_eq!(cpp(src), None);
}

#[test]
fn a_column_after_the_name_still_finds_it() {
    let src = "void F(int Count)\n{\n\treturn Count;\n}\n";
    // Right after the last `t` of the use on line 3.
    let found = local_declaration(src, false, "Count", 3, 13, &[]);
    assert_eq!(
        found,
        Some(LocalDeclaration {
            line: 1,
            column: 11
        })
    );
}

#[test]
fn columns_count_characters() {
    let src = "void F(int Count)\n{\n\tauto S = \"é\"; Use(‸Count);\n}\n";
    assert_eq!(cpp(src), Some((1, 11)));
    let src = "void F()\n{\n\tauto S = \"é\"; int Count = 0; Use(‸Count);\n}\n";
    assert_eq!(cpp(src), Some((3, 19)));
}

#[test]
fn a_csharp_local_and_parameter() {
    let src = "class A\n{\n\tvoid F(int count)\n\t{\n\t\tvar total = 0;\n\t\ttotal += ‸count;\n\t\tUse(‸total);\n\t}\n}\n";
    assert_eq!(cs(src), Some((3, 12)));
    let src =
        "class A\n{\n\tvoid F(int count)\n\t{\n\t\tvar total = 0;\n\t\tUse(‸total);\n\t}\n}\n";
    assert_eq!(cs(src), Some((5, 6)));
}

#[test]
fn csharp_loops_catch_lambda_and_patterns() {
    let src = "class A\n{\n\tvoid F(List<int> xs)\n\t{\n\t\tforeach (var item in xs)\n\t\t{\n\t\t\tUse(‸item);\n\t\t}\n\t}\n}\n";
    assert_eq!(cs(src), Some((5, 15)));
    let src = "class A\n{\n\tvoid F()\n\t{\n\t\ttry { }\n\t\tcatch (Exception ex)\n\t\t{\n\t\t\tUse(‸ex);\n\t\t}\n\t}\n}\n";
    assert_eq!(cs(src), Some((6, 19)));
    let src = "class A\n{\n\tvoid F(List<int> xs)\n\t{\n\t\txs.Select(x => ‸x + 1);\n\t}\n}\n";
    assert_eq!(cs(src), Some((5, 12)));
    let src =
        "class A\n{\n\tvoid F(List<int> xs)\n\t{\n\t\txs.Select((int x) => ‸x + 1);\n\t}\n}\n";
    assert_eq!(cs(src), Some((5, 17)));
    let src =
        "class A\n{\n\tvoid F(object o)\n\t{\n\t\tif (o is string s)\n\t\t\tUse(‸s);\n\t}\n}\n";
    assert_eq!(cs(src), Some((5, 18)));
    let src =
        "class A\n{\n\tvoid F()\n\t{\n\t\tint.TryParse(\"1\", out var n);\n\t\tUse(‸n);\n\t}\n}\n";
    assert_eq!(cs(src), Some((5, 28)));
}

#[test]
fn a_csharp_field_or_member_is_not_a_local() {
    let src = "class A\n{\n\tint count;\n\tvoid F() { Use(‸count); }\n}\n";
    assert_eq!(cs(src), None);
    let src = "class A\n{\n\tvoid F(int count)\n\t{\n\t\tthis.‸count = count;\n\t}\n}\n";
    assert_eq!(cs(src), None);
}

#[test]
fn a_csharp_primary_constructor_parameter() {
    let src = "class A(int size)\n{\n\tint Get() => ‸size;\n}\n";
    assert_eq!(cs(src), Some((1, 12)));
}

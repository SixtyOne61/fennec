use super::*;

/// `kind qualified_name line d|-`, one per symbol, in file order.
fn list(src: &str) -> Vec<String> {
    parse_csharp(src)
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
    parse_csharp(src)
        .symbols
        .into_iter()
        .find(|s| s.qualified_name == qualified)
        .unwrap_or_else(|| panic!("no symbol {qualified}"))
}

// The shape of an Unreal module rules file.
const BUILD_CS: &str = r#"using UnrealBuildTool;

public class Bastion : ModuleRules
{
	public Bastion(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new string[] { "Core", "Engine" });
	}
}
"#;

const TARGET_CS: &str = r#"using UnrealBuildTool;
using System.Collections.Generic;

public class BastionTarget : TargetRules
{
	public BastionTarget(TargetInfo Target) : base(Target)
	{
		Type = TargetType.Game;
		DefaultBuildSettings = BuildSettingsVersion.V5;
		ExtraModuleNames.Add("Bastion");
	}
}
"#;

const SERVICE_CS: &str = r#"namespace Acme.Billing
{
    public interface IInvoiceService
    {
        Invoice Create(int customer);
        decimal Total { get; }
        event EventHandler Changed;
    }

    public class InvoiceService : IInvoiceService, IDisposable
    {
        private readonly List<Invoice> _items = new();
        public const int Max = 10, Min = 1;
        public decimal Total { get; private set; }
        public event EventHandler Changed;
        public Invoice this[int i] => _items[i];

        public InvoiceService() { }
        ~InvoiceService() { }

        public Invoice Create(int customer)
        {
            int local = 3;
            return new Invoice();
        }

        public static InvoiceService operator +(InvoiceService a, InvoiceService b) => a;

        public enum Mode { Fast, Slow = 2 }
        public delegate void Callback(int x);
        public struct Entry { public int Key; }
    }
}
"#;

#[test]
fn an_unreal_module_rules_file_has_its_class_and_constructor() {
    assert_eq!(
        list(BUILD_CS),
        ["class Bastion 3 d", "method Bastion.Bastion 5 d",]
    );
}

#[test]
fn an_unreal_target_file_has_its_class_and_constructor() {
    assert_eq!(
        list(TARGET_CS),
        [
            "class BastionTarget 4 d",
            "method BastionTarget.BastionTarget 6 d",
        ]
    );
}

#[test]
fn a_dotnet_file_gives_types_and_members_with_their_scope() {
    assert_eq!(
        list(SERVICE_CS),
        [
            "namespace Acme.Billing 1 d",
            "interface Acme.Billing.IInvoiceService 3 d",
            "method Acme.Billing.IInvoiceService.Create 5 -",
            "property Acme.Billing.IInvoiceService.Total 6 -",
            "field Acme.Billing.IInvoiceService.Changed 7 d",
            "class Acme.Billing.InvoiceService 10 d",
            "field Acme.Billing.InvoiceService._items 12 d",
            "field Acme.Billing.InvoiceService.Max 13 d",
            "field Acme.Billing.InvoiceService.Min 13 d",
            "property Acme.Billing.InvoiceService.Total 14 d",
            "field Acme.Billing.InvoiceService.Changed 15 d",
            "property Acme.Billing.InvoiceService.this 16 d",
            "method Acme.Billing.InvoiceService.InvoiceService 18 d",
            "method Acme.Billing.InvoiceService.~InvoiceService 19 d",
            "method Acme.Billing.InvoiceService.Create 21 d",
            "enum Acme.Billing.InvoiceService.Mode 29 d",
            "enum_value Acme.Billing.InvoiceService.Mode.Fast 29 d",
            "enum_value Acme.Billing.InvoiceService.Mode.Slow 29 d",
            "typedef Acme.Billing.InvoiceService.Callback 30 d",
            "struct Acme.Billing.InvoiceService.Entry 31 d",
            "field Acme.Billing.InvoiceService.Entry.Key 31 d",
        ]
    );
}

#[test]
fn locals_and_operators_are_not_indexed() {
    let names = list(SERVICE_CS).join("\n");
    assert!(!names.contains("local"));
    assert!(!names.contains("operator"));
}

#[test]
fn a_file_scoped_namespace_covers_the_rest_of_the_file() {
    let src = "namespace Game.Core;\n\npublic record Point(int X, int Y);\n\npublic readonly struct Id { }\n\ninternal static class Util\n{\n    public static int Twice(int v) => v * 2;\n}\n";
    assert_eq!(
        list(src),
        [
            "namespace Game.Core 1 d",
            "class Game.Core.Point 3 d",
            "struct Game.Core.Id 5 d",
            "class Game.Core.Util 7 d",
            "method Game.Core.Util.Twice 9 d",
        ]
    );
    assert_eq!(find(src, "Game.Core").name, "Core");
    assert_eq!(find(src, "Game.Core").container, "Game");
}

#[test]
fn abstract_members_are_declarations() {
    let src = "abstract class Shape\n{\n    public abstract double Area();\n    public abstract string Name { get; }\n    public virtual double Perimeter() => 0;\n}\n";
    assert_eq!(
        list(src),
        [
            "class Shape 1 d",
            "method Shape.Area 3 -",
            "property Shape.Name 4 -",
            "method Shape.Perimeter 5 d",
        ]
    );
}

#[test]
fn nested_types_and_generics_use_the_plain_name() {
    let src = "class Outer<T> where T : class\n{\n    class Inner { }\n    public T Get<U>(U u) => default;\n}\n";
    assert_eq!(
        list(src),
        [
            "class Outer 1 d",
            "class Outer.Inner 3 d",
            "method Outer.Get 4 d"
        ]
    );
}

#[test]
fn declarations_inside_conditional_compilation_are_found() {
    let src =
        "class A\n{\n#if DEBUG\n    void Trace() { }\n#else\n    void Quiet() { }\n#endif\n}\n";
    assert_eq!(
        list(src),
        ["class A 1 d", "method A.Trace 4 d", "method A.Quiet 6 d"]
    );
}

#[test]
fn a_syntax_error_does_not_lose_the_rest_of_the_file() {
    let src = "class A\n{\n    void Broken( { \n}\n\nclass B\n{\n    void Fine() { }\n}\n";
    let symbols = list(src).join("\n");
    assert!(symbols.contains("class B 6 d"), "{symbols}");
    assert!(symbols.contains("method B.Fine 8 d"), "{symbols}");
}

#[test]
fn positions_point_at_the_name() {
    let s = find(SERVICE_CS, "Acme.Billing.InvoiceService.Create");
    assert_eq!((s.line, s.column), (21, 23));
    assert_eq!(s.container, "Acme.Billing.InvoiceService");
    assert_eq!(s.name, "Create");
}

#[test]
fn a_byte_order_mark_does_not_hide_the_first_declaration() {
    let src = "\u{feff}class First { }\n";
    assert_eq!(list(src), ["class First 1 d"]);
    // The three bytes of the mark still count in the column.
    assert_eq!(find(src, "First").column, 9);
}

#[test]
fn there_are_no_includes_and_empty_files_are_fine() {
    assert!(
        parse_csharp("using System;\nusing static System.Math;\n")
            .includes
            .is_empty()
    );
    assert_eq!(parse_csharp(""), FileSymbols::default());
    assert_eq!(parse_csharp("// nothing\n"), FileSymbols::default());
}

#[test]
fn top_level_statements_index_nothing_but_the_types_around_them() {
    let src = "var x = 3;\nConsole.WriteLine(x);\n\nclass Helper { }\n";
    assert_eq!(list(src), ["class Helper 4 d"]);
}

#[test]
fn a_symbol_knows_where_its_declaration_ends() {
    let src = "namespace Tools;\n\
               \n\
               /// Builds things.\n\
               public class Builder\n\
               {\n\
               \tpublic int Count { get; set; }\n\
               \n\
               \tpublic void Run()\n\
               \t{\n\
               \t\tCount++;\n\
               \t}\n\
               }\n";
    let end = |q: &str| {
        let s = find(src, q);
        (s.line, s.end_line)
    };
    assert_eq!(end("Tools.Builder"), (4, 12));
    assert_eq!(end("Tools.Builder.Count"), (6, 6));
    assert_eq!(end("Tools.Builder.Run"), (8, 11));
}

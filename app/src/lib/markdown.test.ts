import { describe, expect, it } from "vitest";
import { parseInline, parseMarkdown, parseRef, plain, type Block, type Inline } from "./markdown";

const text = (s: string): Inline => ({ t: "text", text: s });

describe("code locations", () => {
  it("reads file:line, a range, a column and Windows or nested paths", () => {
    expect(parseRef("Source/Game/Foo.cpp:42")).toEqual({ file: "Source/Game/Foo.cpp", line: 42 });
    expect(parseRef("Foo.h:7-19")).toEqual({ file: "Foo.h", line: 7, endLine: 19 });
    expect(parseRef("Foo.h:7:12")).toEqual({ file: "Foo.h", line: 7 });
    expect(parseRef("C:\\Game\\Source\\Foo.cpp:3")).toEqual({ file: "C:/Game/Source/Foo.cpp", line: 3 });
    expect(parseRef("  Foo.cs:1  ")).toEqual({ file: "Foo.cs", line: 1 });
    // A range that runs backwards is just the first line.
    expect(parseRef("Foo.h:19-7")).toEqual({ file: "Foo.h", line: 19 });
  });

  it("does not take other things for locations", () => {
    for (const s of ["std::vector", "e.g.: 3", "Foo.cpp", "Foo.cpp:", "Foo.cpp:abc", "v1.2:3x", "Foo::Bar:12", "http://localhost:8080"]) {
      expect(parseRef(s), s).toBeNull();
    }
  });

  it("finds locations inside a sentence", () => {
    const r = parseInline("Voir Source/Foo.cpp:42 et Bar.h:7.");
    expect(r).toEqual([
      text("Voir "),
      { t: "ref", text: "Source/Foo.cpp:42", code: false, file: "Source/Foo.cpp", line: 42 },
      text(" et "),
      { t: "ref", text: "Bar.h:7", code: false, file: "Bar.h", line: 7 },
      text("."),
    ]);
  });

  it("makes a link of a location written in backticks", () => {
    expect(parseInline("`Source/Foo.cpp:42`")).toEqual([
      { t: "ref", text: "Source/Foo.cpp:42", code: true, file: "Source/Foo.cpp", line: 42 },
    ]);
    expect(parseInline("`Foo::Bar()`")).toEqual([{ t: "code", text: "Foo::Bar()" }]);
  });
});

describe("inline", () => {
  it("reads code, strong and emphasis", () => {
    expect(parseInline("a `b` **c** *d* e")).toEqual([
      text("a "),
      { t: "code", text: "b" },
      text(" "),
      { t: "strong", children: [text("c")] },
      text(" "),
      { t: "em", children: [text("d")] },
      text(" e"),
    ]);
  });

  it("leaves identifiers with underscores and stars alone", () => {
    expect(parseInline("_SpawningNPCId et a * b * c")).toEqual([text("_SpawningNPCId et a * b * c")]);
  });

  it("keeps an unclosed marker as text while the answer is streaming", () => {
    expect(parseInline("un **gras en cours")).toEqual([text("un **gras en cours")]);
    expect(parseInline("du `code en cours")).toEqual([text("du `code en cours")]);
  });

  it("keeps the text of a link and drops its address", () => {
    const r = parseInline("voir [la doc](https://example.com/x) ici");
    expect(r.map(plain).join("")).toBe("voir la doc ici");
    expect(JSON.stringify(r)).not.toContain("example.com");
  });

  it("never produces markup: tags stay text", () => {
    expect(parseInline("<img src=x onerror=alert(1)>")).toEqual([text("<img src=x onerror=alert(1)>")]);
  });
});

describe("blocks", () => {
  const kinds = (b: Block[]) => b.map((x) => x.t);

  it("reads headings, paragraphs and quotes", () => {
    const b = parseMarkdown("# Titre\n\nUne ligne\nsuite.\n\n> cite\n> encore\n\n## Sous-titre ##");
    expect(kinds(b)).toEqual(["heading", "para", "quote", "heading"]);
    expect(b[1]).toEqual({ t: "para", children: [text("Une ligne suite.")] });
    expect(b[3]).toMatchObject({ level: 2 });
  });

  it("reads a fenced code block with its language, and an unclosed one", () => {
    const b = parseMarkdown("avant\n```cpp\nint x = 1;\n\nreturn x;\n```\naprès");
    expect(b[1]).toEqual({ t: "code", lang: "cpp", text: "int x = 1;\n\nreturn x;" });
    expect(kinds(b)).toEqual(["para", "code", "para"]);
    const open = parseMarkdown("```cs\nvar a = 1;\nvar b");
    expect(open).toEqual([{ t: "code", lang: "cs", text: "var a = 1;\nvar b" }]);
    // A longer fence is not closed by a shorter one.
    expect(parseMarkdown("````\n```\nx\n```\n````")[0]).toMatchObject({ text: "```\nx\n```" });
  });

  it("reads bullet and numbered lists, nested by indentation", () => {
    const b = parseMarkdown("- un\n- deux\n  - sous-point\n- trois\n\n1. a\n2. b");
    expect(b[0]).toMatchObject({ t: "list", ordered: false });
    expect((b[0] as Extract<Block, { t: "list" }>).items.map((i) => [i.depth, i.children.map(plain).join("")])).toEqual([
      [0, "un"],
      [0, "deux"],
      [1, "sous-point"],
      [0, "trois"],
    ]);
    expect(b[1]).toMatchObject({ t: "list", ordered: true });
  });

  it("joins the continuation lines of a list item", () => {
    const b = parseMarkdown("- un point\n  qui continue\n- autre");
    const items = (b[0] as Extract<Block, { t: "list" }>).items;
    expect(items.map((i) => i.children.map(plain).join(""))).toEqual(["un point qui continue", "autre"]);
  });

  it("shows a table as plain text and ignores rules", () => {
    const b = parseMarkdown("| a | b |\n|---|---|\n| 1 | 2 |\n\n---\n\nfin");
    expect(b[0]).toEqual({ t: "code", lang: "", text: "| a | b |\n|---|---|\n| 1 | 2 |" });
    expect(kinds(b)).toEqual(["code", "para"]);
  });

  it("copes with empty text, Windows line ends and a partial first line", () => {
    expect(parseMarkdown("")).toEqual([]);
    expect(parseMarkdown("a\r\nb")).toEqual([{ t: "para", children: [text("a b")] }]);
    expect(parseMarkdown("#")).toEqual([{ t: "para", children: [text("#")] }]);
  });
});

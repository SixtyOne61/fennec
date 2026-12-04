// Server-side render of an answer: what the panel would draw.
import { describe, expect, it } from "vitest";
import { render } from "svelte/server";
import Markdown from "./Markdown.svelte";

/** The markup without Svelte's hydration comments. */
const html = (text: string) => render(Markdown, { props: { text } }).body.replace(/<!--.*?-->/g, "");
/** The text a reader sees. */
const shown = (text: string) =>
  html(text)
    .replace(/<[^>]*>/g, "")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&amp;/g, "&");

describe("Markdown (answer of the AI panel)", () => {
  it("draws what the model writes as text, never as markup", () => {
    const out = html("Voir <img src=x onerror=alert(1)> et <script>alert(2)</script>");
    expect(out).not.toContain("<img");
    expect(out).not.toContain("<script");
    expect(out).toContain("&lt;img src=x onerror=alert(1)>");
    expect(shown("<b>x</b>")).toBe("<b>x</b>");
    // Also inside code and a code block.
    expect(html("`<img src=x>`")).not.toContain("<img");
    expect(html("```\n<script>x</script>\n```")).not.toContain("<script");
  });

  it("makes a button of a cited location, in text and in backticks", () => {
    const out = html("Voir `Source/Foo.cpp:42` et Bar.h:7-9.");
    expect(out.match(/<button/g)).toHaveLength(2);
    expect(out).toContain(">Source/Foo.cpp:42</button>");
    expect(out).toContain(">Bar.h:7-9</button>");
    expect(out).toMatch(/class="ref[^"]* code"/);
    expect(out).toContain('title="Open Source/Foo.cpp at line 42"');
  });

  it("colors the code blocks with the viewer's classes, and keeps their text", () => {
    const code = "int x = 1; // un\nreturn x;";
    const out = html("```cpp\n" + code + "\n```");
    expect(out).toMatch(/<span class="tok-keyword[^"]*">return<\/span>/);
    expect(out).toContain("tok-comment");
    expect(out).toContain("tok-typeName");
    expect(shown("```cpp\n" + code + "\n```")).toBe(code);
    // C# too.
    expect(html("```csharp\npublic class A {}\n```")).toContain("tok-keyword");
  });

  it("draws an unknown language and an unclosed block as plain code", () => {
    expect(html("```python\nprint(1)\n```")).not.toContain("tok-");
    expect(shown("```python\nprint(1)\n```")).toBe("print(1)");
    // Still streaming: colored as far as it goes.
    expect(shown("```cpp\nint x")).toBe("int x");
  });

  it("draws headings, lists and emphasis", () => {
    const out = html("# Titre\n\n- un\n  - deux\n\n**gras** et *italique*");
    expect(out).toMatch(/<h3[ >]/);
    expect(out).toMatch(/<ul[ >]/);
    expect(out.match(/<li/g)).toHaveLength(2);
    expect(out).toContain("<strong>gras</strong>");
    expect(out).toContain("<em>italique</em>");
    expect(out).toContain("margin-left: 16px");
  });

  it("an empty answer draws nothing", () => {
    expect(html("")).not.toContain("<p");
  });
});

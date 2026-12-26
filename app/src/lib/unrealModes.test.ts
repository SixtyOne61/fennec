import { StreamLanguage, type StreamParser } from "@codemirror/language";
import { highlightTree, tagHighlighter, tags } from "@lezer/highlight";
import { describe, expect, it } from "vitest";
import { hlsl, unrealIni } from "./unrealModes";

const names = tagHighlighter([
  { tag: tags.keyword, class: "keyword" },
  { tag: tags.typeName, class: "type" },
  { tag: tags.propertyName, class: "key" },
  { tag: tags.comment, class: "comment" },
  { tag: tags.string, class: "string" },
  { tag: tags.number, class: "number" },
  { tag: tags.atom, class: "atom" },
  { tag: tags.meta, class: "meta" },
]);

function tokens<S>(mode: StreamParser<S>, text: string): string[] {
  const out: string[] = [];
  highlightTree(StreamLanguage.define(mode).parser.parse(text), names, (from, to, cls) => out.push(`${cls}:${text.slice(from, to)}`));
  return out;
}

describe("unrealIni", () => {
  it("reads sections, operators, keys and values", () => {
    expect(tokens(unrealIni, "; note\n[/Script/Engine.Engine]\n+Paths=(N=\"a;b\",X=1.5)\nbOn=True\n!Old=ClearArray")).toEqual([
      "comment:; note",
      "type:[/Script/Engine.Engine]",
      "keyword:+",
      "key:Paths",
      'string:"a;b"',
      "number:1.5",
      "key:bOn",
      "atom:True",
      "keyword:!",
      "key:Old",
    ]);
  });
  it("does not take part of a path or a name for a number", () => {
    expect(tokens(unrealIni, "A=/Game/Map_01.Map2")).toEqual(["key:A"]);
  });
});

describe("hlsl", () => {
  it("knows shader types and keeps the comment of a directive", () => {
    const got = tokens(hlsl, '#include "/Engine/Private/Common.ush" // c\nfloat4 Main(in float3x3 M) { return 1; }\nRWTexture2D<float> T;');
    expect(got).toContain('meta:#include "/Engine/Private/Common.ush" ');
    expect(got).toContain("comment:// c");
    for (const type of ["float4", "float3x3", "RWTexture2D", "float"]) expect(got).toContain(`type:${type}`);
    expect(got).toContain("keyword:return");
  });
});

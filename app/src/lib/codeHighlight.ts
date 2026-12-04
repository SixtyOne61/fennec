// Syntax colors for the code blocks of an answer: the same parsers as the
// viewer (C++ and C#), with the same colors (`--cm-*` tokens, see app.css).
import { cpp } from "@codemirror/lang-cpp";
import { StreamLanguage } from "@codemirror/language";
import { csharp } from "@codemirror/legacy-modes/mode/clike";
import { classHighlighter, highlightCode } from "@lezer/highlight";

/** A run of code text and the class its color comes from (`tok-keyword`...), if any. */
export interface Run {
  text: string;
  cls: string;
}

type Parser = ReturnType<typeof cpp>["language"]["parser"];

let cppParser: Parser | null = null;
let csParser: Parser | null = null;

/** The parser of a fence's language (`cpp`, `c++`, `cs`...), `null` for plain text. */
function parserFor(lang: string): Parser | null {
  const l = lang.toLowerCase();
  if (["cpp", "c++", "c", "cc", "cxx", "h", "hpp", "hh", "inl", "ue", "unrealcpp"].includes(l)) return (cppParser ??= cpp().language.parser);
  if (["cs", "csharp", "c#"].includes(l)) return (csParser ??= StreamLanguage.define(csharp).parser);
  return null;
}

/** The lines of `code` as runs: `lines[i]` is the i-th line. Unknown languages come back uncolored. */
export function highlightLines(code: string, lang: string): Run[][] {
  const parser = parserFor(lang);
  const lines: Run[][] = [[]];
  const text = (t: string, cls: string) => {
    if (t) lines[lines.length - 1].push({ text: t, cls });
  };
  if (!parser) {
    code.split("\n").forEach((l, i) => {
      if (i) lines.push([]);
      text(l, "");
    });
    return lines;
  }
  highlightCode(
    code,
    parser.parse(code),
    classHighlighter,
    text,
    () => lines.push([]),
  );
  return lines;
}

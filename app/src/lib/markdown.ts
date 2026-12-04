// A small Markdown reader for the answers of the AI panel. It produces a
// tree, never HTML: the panel renders it with Svelte, so nothing the model
// writes can inject markup. It copes with a text that is still being written
// (an unclosed code block or an unclosed `*`).
//
// Supported: headings, paragraphs, bullet and numbered lists (nested by
// indentation), quotes, fenced code blocks, tables (shown as plain text),
// `code`, **strong**, *emphasis*. Links `[text](url)` keep their text only:
// the only links of the panel are code locations.

/** A code location the model cited: `path/file.cpp:42`, `file.cpp:42-60`. */
export interface CodeRef {
  file: string;
  line: number;
  endLine?: number;
}

export type Inline =
  | { t: "text"; text: string }
  | { t: "code"; text: string }
  | { t: "strong"; children: Inline[] }
  | { t: "em"; children: Inline[] }
  | ({ t: "ref"; text: string; code: boolean } & CodeRef);

export interface ListItem {
  /** 0 for a top level item. */
  depth: number;
  children: Inline[];
}

export type Block =
  | { t: "heading"; level: 1 | 2 | 3 | 4; children: Inline[] }
  | { t: "para"; children: Inline[] }
  | { t: "code"; lang: string; text: string }
  | { t: "list"; ordered: boolean; items: ListItem[] }
  | { t: "quote"; children: Inline[] };

// A path (drive or folders allowed) ending in a file name with an extension,
// then `:line`, optionally `-endLine` or `:column`. `std::vector` and
// `e.g.:` are not locations: the extension must start with a letter and the
// line must be a number.
const REF = /((?:[A-Za-z]:[\\/])?(?:[\w.\-+]+[\\/])*[\w\-+]+\.[A-Za-z][A-Za-z0-9]{0,5}):(\d{1,7})(?::\d{1,4})?(?:[-\u2013](\d{1,7}))?(?![\w/\\])/;

/** The location written in `text` when all of it is one, else `null`. */
export function parseRef(text: string): CodeRef | null {
  const m = REF.exec(text.trim());
  if (!m || m.index !== 0 || m[0].length !== text.trim().length) return null;
  return refOf(m);
}

function refOf(m: RegExpExecArray): CodeRef {
  const line = Number(m[2]);
  const end = m[3] ? Number(m[3]) : undefined;
  return { file: m[1].replace(/\\/g, "/"), line, ...(end !== undefined && end >= line ? { endLine: end } : {}) };
}

/** `text` as inlines, with the locations it holds turned into refs. */
function withRefs(text: string): Inline[] {
  const out: Inline[] = [];
  let rest = text;
  for (;;) {
    const m = REF.exec(rest);
    if (!m) break;
    if (m.index > 0) out.push({ t: "text", text: rest.slice(0, m.index) });
    out.push({ t: "ref", text: m[0], code: false, ...refOf(m) });
    rest = rest.slice(m.index + m[0].length);
  }
  if (rest) out.push({ t: "text", text: rest });
  return out;
}

export function parseInline(src: string): Inline[] {
  const out: Inline[] = [];
  let text = "";
  const flush = () => {
    if (text) out.push(...withRefs(text));
    text = "";
  };
  let i = 0;
  while (i < src.length) {
    const c = src[i];
    if (c === "`") {
      const close = src.indexOf("`", i + 1);
      if (close > i + 1) {
        flush();
        const code = src.slice(i + 1, close);
        const ref = parseRef(code);
        out.push(ref ? { t: "ref", text: code, code: true, ...ref } : { t: "code", text: code });
        i = close + 1;
        continue;
      }
    } else if (c === "*" && src[i + 1] === "*") {
      const close = src.indexOf("**", i + 2);
      if (close > i + 2) {
        flush();
        out.push({ t: "strong", children: parseInline(src.slice(i + 2, close)) });
        i = close + 2;
        continue;
      }
    } else if (c === "*" && src[i + 1] !== " " && src[i + 1] !== "*" && src[i + 1] !== undefined) {
      const close = src.indexOf("*", i + 1);
      if (close > i + 1 && src[close - 1] !== " " && src[close + 1] !== "*") {
        flush();
        out.push({ t: "em", children: parseInline(src.slice(i + 1, close)) });
        i = close + 1;
        continue;
      }
    } else if (c === "[") {
      // [text](url): the text only.
      const m = /^\[([^\]\n]+)\]\(([^)\s]*)\)/.exec(src.slice(i));
      if (m) {
        flush();
        out.push(...parseInline(m[1]));
        i += m[0].length;
        continue;
      }
    }
    text += c;
    i++;
  }
  flush();
  return out;
}

const FENCE = /^\s{0,3}(`{3,}|~{3,})\s*([\w+#.-]*)/;
const BULLET = /^(\s*)([-*+])\s+(.*)$/;
const NUMBERED = /^(\s*)\d{1,3}[.)]\s+(.*)$/;
const HEADING = /^\s{0,3}(#{1,4})\s+(.*?)\s*#*\s*$/;

export function parseMarkdown(src: string): Block[] {
  const lines = src.replace(/\r\n?/g, "\n").split("\n");
  const blocks: Block[] = [];
  let para: string[] = [];
  const endPara = () => {
    if (para.length) blocks.push({ t: "para", children: parseInline(para.join(" ")) });
    para = [];
  };
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    const fence = FENCE.exec(line);
    if (fence) {
      endPara();
      const body: string[] = [];
      i++;
      // Unclosed (still streaming): the rest is the code.
      while (i < lines.length && !new RegExp(`^\\s{0,3}${fence[1][0]}{${fence[1].length},}\\s*$`).test(lines[i])) body.push(lines[i++]);
      i++;
      blocks.push({ t: "code", lang: fence[2].toLowerCase(), text: body.join("\n") });
      continue;
    }
    if (!line.trim()) {
      endPara();
      i++;
      continue;
    }
    const heading = HEADING.exec(line);
    if (heading) {
      endPara();
      blocks.push({ t: "heading", level: heading[1].length as 1 | 2 | 3 | 4, children: parseInline(heading[2]) });
      i++;
      continue;
    }
    if (/^\s{0,3}([-*_])(\s*\1){2,}\s*$/.test(line)) {
      endPara();
      i++;
      continue;
    }
    if (line.trimStart().startsWith("|")) {
      endPara();
      const rows: string[] = [];
      while (i < lines.length && lines[i].trimStart().startsWith("|")) rows.push(lines[i++]);
      blocks.push({ t: "code", lang: "", text: rows.join("\n") });
      continue;
    }
    if (/^\s{0,3}>\s?/.test(line)) {
      endPara();
      const q: string[] = [];
      while (i < lines.length && /^\s{0,3}>\s?/.test(lines[i])) q.push(lines[i++].replace(/^\s{0,3}>\s?/, ""));
      blocks.push({ t: "quote", children: parseInline(q.join(" ")) });
      continue;
    }
    if (BULLET.test(line) || NUMBERED.test(line)) {
      endPara();
      const first = NUMBERED.test(line) && !BULLET.test(line);
      const items: ListItem[] = [];
      let indents: number[] = [];
      while (i < lines.length) {
        const b = BULLET.exec(lines[i]);
        const n = b ? null : NUMBERED.exec(lines[i]);
        if (b || n) {
          const indent = (b ? b[1] : n![1]).replace(/\t/g, "  ").length;
          while (indents.length && indent < indents[indents.length - 1]) indents.pop();
          if (!indents.length || indent > indents[indents.length - 1]) indents.push(indent);
          items.push({ depth: indents.length - 1, children: parseInline(b ? b[3] : n![2]) });
          i++;
        } else if (lines[i].trim() && /^\s{2,}\S/.test(lines[i]) && items.length && !FENCE.test(lines[i])) {
          // A continuation line of the last item.
          const last = items[items.length - 1];
          last.children = parseInline(
            (last.children.map(plain).join("") + " " + lines[i].trim()).trim(),
          );
          i++;
        } else break;
      }
      indents = [];
      blocks.push({ t: "list", ordered: first, items });
      continue;
    }
    para.push(line.trim());
    i++;
  }
  endPara();
  return blocks;
}

/** The text of an inline, markers removed. */
export function plain(inline: Inline): string {
  if (inline.t === "text" || inline.t === "code" || inline.t === "ref") return inline.text;
  return inline.children.map(plain).join("");
}

// CodeMirror setup, imported dynamically by FileViewer so it costs nothing
// until a file is opened.
import { cpp } from "@codemirror/lang-cpp";
import {
  HighlightStyle,
  StreamLanguage,
  bracketMatching,
  foldGutter,
  syntaxHighlighting,
} from "@codemirror/language";
import { csharp } from "@codemirror/legacy-modes/mode/clike";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { EditorSelection, EditorState, type Extension } from "@codemirror/state";
import {
  EditorView,
  drawSelection,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import { tags } from "@lezer/highlight";

function languageFor(path: string): Extension {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  if (["c", "cc", "cpp", "cxx", "h", "hh", "hpp", "hxx", "inl", "ipp"].includes(ext)) return cpp();
  if (ext === "cs") return StreamLanguage.define(csharp);
  return [];
}

// Colors come from the app's CSS tokens, so light/dark just work.
const highlight = HighlightStyle.define([
  { tag: [tags.keyword, tags.modifier, tags.operatorKeyword], color: "var(--cm-keyword)" },
  { tag: [tags.string, tags.special(tags.string), tags.character], color: "var(--cm-string)" },
  { tag: [tags.number, tags.bool, tags.null], color: "var(--cm-number)" },
  { tag: [tags.comment, tags.lineComment, tags.blockComment], color: "var(--cm-comment)", fontStyle: "italic" },
  { tag: [tags.typeName, tags.className, tags.namespace], color: "var(--cm-type)" },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: "var(--cm-function)" },
  { tag: [tags.processingInstruction, tags.meta], color: "var(--cm-meta)" },
]);

const theme = EditorView.theme({
  "&": { height: "100%", fontSize: "12.5px", backgroundColor: "var(--bg-elev)", color: "var(--text)" },
  ".cm-scroller": { fontFamily: "var(--font-mono)", lineHeight: "1.55" },
  ".cm-gutters": { backgroundColor: "var(--bg-elev)", color: "var(--text-faint)", border: "none" },
  ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--accent-soft) 60%, transparent)" },
  ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--accent)" },
  ".cm-selectionBackground, &.cm-focused .cm-selectionBackground": { backgroundColor: "var(--bg-active) !important" },
  "&.cm-ctrl .cm-content, &.cm-ctrl .cm-line": { cursor: "pointer" },
  ".cm-cursor": { borderLeftColor: "var(--accent)" },
  ".cm-panels": { backgroundColor: "var(--bg)", color: "var(--text)" },
});

/**
 * Ctrl+click (Cmd+click) on code calls `onDefinition` with the line number
 * (from 1), the line's text and the click's offset in it. While Ctrl is
 * held the pointer turns into a hand, so the click looks possible.
 */
function ctrlClick(onDefinition: (line: number, lineText: string, column: number) => void): Extension {
  return EditorView.domEventHandlers({
    mousemove(e, view) {
      view.dom.classList.toggle("cm-ctrl", e.ctrlKey || e.metaKey);
    },
    mouseleave(_e, view) {
      view.dom.classList.remove("cm-ctrl");
    },
    mousedown(e, view) {
      if (e.button !== 0 || !(e.ctrlKey || e.metaKey)) return false;
      const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
      if (pos == null) return false;
      const line = view.state.doc.lineAt(pos);
      e.preventDefault();
      onDefinition(line.number, line.text, pos - line.from);
      return true;
    },
  });
}

export function createViewer(
  parent: HTMLElement,
  path: string,
  content: string,
  line: number | null,
  column: number | null = null,
  onDefinition?: (line: number, lineText: string, column: number) => void,
): EditorView {
  const state = EditorState.create({
    doc: content,
    extensions: [
      lineNumbers(),
      foldGutter(),
      highlightActiveLine(),
      highlightActiveLineGutter(),
      drawSelection(),
      bracketMatching(),
      highlightSelectionMatches(),
      search({ top: true }),
      keymap.of(searchKeymap),
      EditorState.readOnly.of(true),
      EditorView.editable.of(false),
      EditorView.contentAttributes.of({ tabindex: "0" }),
      languageFor(path),
      syntaxHighlighting(highlight),
      theme,
      onDefinition ? ctrlClick(onDefinition) : [],
    ],
  });
  const view = new EditorView({ state, parent });
  if (line) goToLine(view, line, column);
  return view;
}

/** Moves the cursor to `line` (and `column`, counted from 1) and centers it. */
export function goToLine(view: EditorView, line: number, column: number | null = null) {
  const l = view.state.doc.line(Math.min(Math.max(1, line), view.state.doc.lines));
  const pos = l.from + (column ? Math.min(column - 1, l.length) : 0);
  view.dispatch({
    selection: EditorSelection.cursor(pos),
    effects: EditorView.scrollIntoView(pos, { y: "center" }),
  });
}

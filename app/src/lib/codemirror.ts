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
import { closeSearchPanel, highlightSelectionMatches, openSearchPanel, search, searchKeymap, searchPanelOpen } from "@codemirror/search";
import { Compartment, EditorSelection, EditorState, type Extension } from "@codemirror/state";
import {
  EditorView,
  ViewPlugin,
  type Panel,
  type ViewUpdate,
  drawSelection,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { mount, unmount } from "svelte";
import FindBar from "../components/FindBar.svelte";
import { currentIndex, matchesOf } from "./findMatches";
import { textChange, unixLines } from "./textChange";
import { hlsl, unrealIni } from "./unrealModes";

function languageFor(path: string): Extension {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  if (["c", "cc", "cpp", "cxx", "h", "hh", "hpp", "hxx", "inl", "ipp"].includes(ext)) return cpp();
  if (ext === "cs") return StreamLanguage.define(csharp);
  if (["usf", "ush", "hlsl", "hlsli"].includes(ext)) return StreamLanguage.define(hlsl);
  if (ext === "ini") return StreamLanguage.define(unrealIni);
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
  // Accent-tinted so it stands out from the active line (accent-soft) and
  // stays a step below the current search match (35%).
  ".cm-selectionBackground": { backgroundColor: "color-mix(in srgb, var(--accent) 18%, transparent) !important" },
  "&.cm-focused .cm-selectionBackground": {
    backgroundColor: "color-mix(in srgb, var(--accent) 28%, transparent) !important",
  },
  // Read-only content would show the arrow; the I-beam says text can be
  // selected. Ctrl (go to definition) still turns it into a hand.
  // `user-select: text` undoes the body's `none` (app.css): without it the
  // webview keeps no DOM selection in the code, so CodeMirror's copy handler
  // ignores Ctrl+C even though the selection is drawn.
  ".cm-content": { cursor: "text", userSelect: "text" },
  "&.cm-ctrl .cm-content, &.cm-ctrl .cm-line": { cursor: "pointer" },
  ".cm-cursor": { borderLeftColor: "var(--accent)" },
  // CodeMirror's own z-index (300) would put the find bar above the app's
  // modals (Ctrl+P…): just above the match ruler is enough.
  ".cm-panels": { backgroundColor: "var(--bg)", color: "var(--text)", zIndex: "6" },
  ".cm-panels.cm-panels-top": { borderBottom: "none" },
  ".cm-searchMatch": {
    backgroundColor: "color-mix(in srgb, var(--warn) 24%, transparent) !important",
    outline: "1px solid color-mix(in srgb, var(--warn) 55%, transparent)",
    borderRadius: "2px",
  },
  ".cm-searchMatch.cm-searchMatch-selected": {
    backgroundColor: "color-mix(in srgb, var(--accent) 35%, transparent) !important",
    outline: "1px solid var(--accent)",
  },
  ".cm-match-ruler": {
    position: "absolute",
    width: "10px",
    zIndex: "5",
    cursor: "pointer",
    backgroundColor: "color-mix(in srgb, var(--bg-sunken) 70%, transparent)",
    borderLeft: "1px solid var(--border)",
  },
  ".cm-match-ruler > div": {
    position: "absolute",
    left: "2px",
    right: "2px",
    height: "2px",
    borderRadius: "1px",
    backgroundColor: "var(--warn)",
    pointerEvents: "none",
  },
  ".cm-match-ruler > div.current": { height: "3px", left: "0", right: "0", backgroundColor: "var(--accent)" },
});

/** The find bar (FindBar.svelte) as CodeMirror's search panel. */
function findPanel(view: EditorView): Panel {
  const dom = document.createElement("div");
  const bar = mount(FindBar, { target: dom, props: { view } });
  return {
    dom,
    top: true,
    // Opened: the field takes the focus, its text selected (as in Rider).
    mount: () => bar.focus(),
    update: () => bar.refresh(),
    destroy: () => void unmount(bar),
  };
}

/**
 * Ctrl+F pressed outside the code (the viewer not focused yet): opens the
 * find bar, or focuses its field when it is already open. As in the code
 * (searchKeymap), a selection on one line becomes the searched text.
 */
export function openFind(view: EditorView) {
  openSearchPanel(view);
}

/**
 * Closes the find bar without moving the focus back to the code: a modal
 * (Ctrl+P…) opening keeps it.
 */
export function closeFind(view: EditorView) {
  if (!searchPanelOpen(view.state)) return;
  const active = view.root.activeElement;
  if (active instanceof HTMLElement && view.dom.contains(active)) active.blur();
  closeSearchPanel(view);
}

function selectMatch(view: EditorView, from: number, to: number) {
  view.dispatch({ selection: EditorSelection.single(from, to), effects: EditorView.scrollIntoView(from, { y: "center" }) });
}

/**
 * While the find bar is open, a strip beside the scrollbar marks the lines
 * with a match (the current one in the accent color). A click goes to the
 * nearest marked match, or scrolls there if none is close.
 */
const matchRuler = ViewPlugin.fromClass(
  class {
    dom: HTMLDivElement;
    marks: { y: number; from: number; to: number }[] = [];
    drawn = "";
    constructor(readonly view: EditorView) {
      this.dom = document.createElement("div");
      this.dom.className = "cm-match-ruler";
      this.dom.style.display = "none";
      this.dom.addEventListener("mousedown", (e) => this.click(e));
      view.dom.appendChild(this.dom);
      this.measure();
    }
    update(_u: ViewUpdate) {
      this.measure();
    }
    measure() {
      this.view.requestMeasure({
        key: this,
        read: (v) => ({
          top: v.scrollDOM.offsetTop,
          height: v.scrollDOM.clientHeight,
          right: v.scrollDOM.offsetWidth - v.scrollDOM.clientWidth,
        }),
        write: (g) => this.draw(g),
      });
    }
    draw(g: { top: number; height: number; right: number }) {
      const state = this.view.state;
      const matches = searchPanelOpen(state) ? matchesOf(state) : [];
      const sel = state.selection.main;
      const cur = currentIndex(matches, sel.from, sel.to);
      const key = `${matches.length}|${matches[0]?.from}|${cur}|${g.top}|${g.height}|${g.right}`;
      if (key === this.drawn) return;
      this.drawn = key;
      if (!matches.length || g.height <= 0) {
        this.dom.style.display = "none";
        this.marks = [];
        return;
      }
      Object.assign(this.dom.style, { display: "block", top: `${g.top}px`, height: `${g.height}px`, right: `${g.right}px` });
      const lines = state.doc.lines;
      const yOf = (pos: number) => Math.round(((state.doc.lineAt(pos).number - 1) / Math.max(1, lines - 1)) * (g.height - 3));
      this.marks = [];
      const seen = new Set<number>();
      const frag = document.createDocumentFragment();
      matches.forEach((m, i) => {
        const y = yOf(m.from);
        if (i !== cur && seen.has(y)) return;
        seen.add(y);
        this.marks.push({ y, from: m.from, to: m.to });
        const d = document.createElement("div");
        d.style.top = `${y}px`;
        if (i === cur) d.className = "current";
        frag.appendChild(d);
      });
      this.dom.replaceChildren(frag);
    }
    click(e: MouseEvent) {
      e.preventDefault(); // keep the focus in the find bar
      const y = e.clientY - this.dom.getBoundingClientRect().top;
      let best: { y: number; from: number; to: number } | null = null;
      for (const m of this.marks) if (!best || Math.abs(m.y - y) < Math.abs(best.y - y)) best = m;
      if (best && Math.abs(best.y - y) <= 6) {
        selectMatch(this.view, best.from, best.to);
      } else {
        const s = this.view.scrollDOM;
        s.scrollTop = (y / this.dom.clientHeight) * s.scrollHeight - s.clientHeight / 2;
      }
    }
    destroy() {
      this.dom.remove();
    }
  },
);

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

/**
 * A gutter slot, left of the line numbers, that a module fills once it is
 * loaded (the `debug` module's breakpoints): empty otherwise.
 */
const moduleGutter = new Compartment();

/** Puts `ext` in the module gutter slot of `view` (`[]` empties it). */
export function setModuleGutter(view: EditorView, ext: Extension) {
  view.dispatch({ effects: moduleGutter.reconfigure(ext) });
}

export function createViewer(
  parent: HTMLElement,
  path: string,
  content: string,
  line: number | null,
  column: number | null = null,
  onDefinition?: (line: number, lineText: string, column: number) => void,
  onCursorLine?: (line: number) => void,
): EditorView {
  const state = EditorState.create({
    doc: content,
    extensions: [
      moduleGutter.of([]),
      lineNumbers(),
      foldGutter(),
      highlightActiveLine(),
      highlightActiveLineGutter(),
      drawSelection(),
      bracketMatching(),
      highlightSelectionMatches(),
      search({ top: true, createPanel: findPanel }),
      keymap.of(searchKeymap),
      matchRuler,
      EditorState.readOnly.of(true),
      EditorView.editable.of(false),
      EditorView.contentAttributes.of({ tabindex: "0" }),
      languageFor(path),
      syntaxHighlighting(highlight),
      theme,
      onDefinition ? ctrlClick(onDefinition) : [],
      // The cursor's line, on selection changes only (nothing per scroll frame).
      onCursorLine
        ? EditorView.updateListener.of((u) => {
            if (u.selectionSet) onCursorLine(u.state.doc.lineAt(u.state.selection.main.head).number);
          })
        : [],
    ],
  });
  const view = new EditorView({ state, parent });
  if (line) goToLine(view, line, column);
  return view;
}

/**
 * Shows `content`, the file read again: only what changed is replaced, so the
 * cursor and the scroll stay on their code. Whether anything changed.
 */
export function updateContent(view: EditorView, content: string): boolean {
  const change = textChange(view.state.doc.toString(), unixLines(content));
  if (!change) return false;
  view.dispatch({ changes: change });
  return true;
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

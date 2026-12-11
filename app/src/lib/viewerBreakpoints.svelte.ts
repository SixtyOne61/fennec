// The breakpoint gutter of the file viewer (module `debug`): loaded with
// import() by FileViewer only while the module is on. A click in the gutter
// toggles the line's breakpoint; a filled dot is bound, a hollow one not
// (yet), its tooltip says why. The line a debug session is stopped at is
// highlighted, in any file, until the debuggee runs again.

import { RangeSet, StateEffect, StateField, type Extension, type Text } from "@codemirror/state";
import { Decoration, EditorView, GutterMarker, gutter, type DecorationSet } from "@codemirror/view";
import { untrack } from "svelte";
import { setModuleGutter } from "./codemirror";
import { debug, toggleBreakpoint } from "./debug.svelte";
import { breakpointsOf, canHaveBreakpoints, gutterMarks, highlightedLocation, type MarkTip } from "./debugState";
import { pathKey } from "./viewerTabs";
import { t } from "./i18n.svelte";

class Dot extends GutterMarker {
  constructor(
    readonly bound: boolean,
    readonly tip: string,
  ) {
    super();
  }
  eq(other: GutterMarker) {
    return other instanceof Dot && other.bound === this.bound && other.tip === this.tip;
  }
  toDOM() {
    const d = document.createElement("div");
    d.className = this.bound ? "cm-bp cm-bp-bound" : "cm-bp";
    d.title = this.tip;
    return d;
  }
}

/** Keeps the gutter as wide as a dot when the file has none. */
class Spacer extends GutterMarker {
  toDOM() {
    const d = document.createElement("div");
    d.className = "cm-bp-spacer";
    return d;
  }
}

interface Mark {
  line: number;
  bound: boolean;
  tip: string;
}

const setMarks = StateEffect.define<Mark[]>();

function build(doc: Text, marks: Mark[]): RangeSet<GutterMarker> {
  return RangeSet.of(
    marks.filter((m) => m.line >= 1 && m.line <= doc.lines).map((m) => new Dot(m.bound, m.tip).range(doc.line(m.line).from)),
    true,
  );
}

const marksField = StateField.define<RangeSet<GutterMarker>>({
  create: () => RangeSet.empty,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setMarks)) return build(tr.state.doc, e.value);
    // Read-only document: positions never move.
    return value;
  },
});

/** The stop line of the file (from 1), or null. */
const setStopLine = StateEffect.define<number | null>();

const stopLine = Decoration.line({ class: "cm-debug-stop" });

const stopField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, tr) {
    for (const e of tr.effects) {
      if (!e.is(setStopLine)) continue;
      const line = e.value;
      if (line == null || line < 1 || line > tr.state.doc.lines) return Decoration.none;
      return Decoration.set([stopLine.range(tr.state.doc.line(line).from)]);
    }
    return value;
  },
  provide: (f) => EditorView.decorations.from(f),
});

const theme = EditorView.theme({
  ".cm-debug-stop": {
    backgroundColor: "color-mix(in srgb, var(--warn) 22%, transparent)",
    boxShadow: "inset 3px 0 0 var(--warn)",
  },
  ".cm-bp-gutter .cm-gutterElement": {
    width: "14px",
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    cursor: "pointer",
  },
  ".cm-bp-gutter .cm-gutterElement:hover": { backgroundColor: "var(--bg-hover)" },
  ".cm-bp, .cm-bp-spacer": { width: "9px", height: "9px", boxSizing: "border-box" },
  ".cm-bp": { borderRadius: "50%", border: "1.5px solid var(--err)" },
  ".cm-bp-bound": { backgroundColor: "var(--err)" },
});

/** The module's slot: the stop line, and the gutter when the file takes breakpoints. */
function slotOf(withGutter: boolean, onToggle: (line: number) => void): Extension {
  return [stopField, theme, withGutter ? gutterOf(onToggle) : []];
}

function gutterOf(onToggle: (line: number) => void): Extension {
  return [
    marksField,
    gutter({
      class: "cm-bp-gutter",
      markers: (v) => v.state.field(marksField),
      initialSpacer: () => new Spacer(),
      domEventHandlers: {
        mousedown(view, block, e) {
          if ((e as MouseEvent).button !== 0) return false;
          onToggle(view.state.doc.lineAt(block.from).number);
          return true;
        },
      },
    }),
  ];
}

function tipText(tip: MarkTip): string {
  switch (tip.kind) {
    case "bound":
      return t("debug.bp.bound");
    case "moved":
      return t("debug.bp.moved", { line: tip.set });
    case "noSession":
      return t("debug.bp.noSession");
    case "pending":
      return t("debug.bp.pending");
    case "message":
      return t("debug.bp.message", { message: tip.message });
  }
}

export interface ViewerBreakpoints {
  /** The file takes breakpoints (a C++ file of the project or the engine). */
  available(): boolean;
  /** Toggles the breakpoint of `line` (context menu). */
  toggle(line: number): void;
  /** Removes the gutter; call before the view is destroyed. */
  detach(): void;
}

/** Shows the breakpoints of `path` and the stop line in `view`, following the debug state. */
export function attachBreakpoints(view: EditorView, path: string): ViewerBreakpoints {
  /** The slot as installed: null before the first run, then with or without the gutter. */
  let installed: boolean | null = null;
  const available = () => canHaveBreakpoints(path, debug.view.roots);
  const toggle = (line: number) => void toggleBreakpoint(path, line);
  const stop = $effect.root(() => {
    $effect(() => {
      const ok = available();
      const marks = ok
        ? gutterMarks(breakpointsOf(debug.view, path), debug.view.phase).map((m) => ({ line: m.line, bound: m.bound, tip: tipText(m.tip) }))
        : [];
      // The selected frame's line (the stop's until another frame is picked).
      const at = highlightedLocation(debug.view);
      const line = at && pathKey(at.path) === pathKey(path) ? at.line : null;
      untrack(() => {
        if (ok !== installed) {
          setModuleGutter(view, slotOf(ok, toggle));
          installed = ok;
        }
        view.dispatch({ effects: ok ? [setMarks.of(marks), setStopLine.of(line)] : setStopLine.of(line) });
      });
    });
  });
  return {
    available,
    toggle,
    detach() {
      stop();
      if (installed != null) setModuleGutter(view, []);
      installed = null;
    },
  };
}

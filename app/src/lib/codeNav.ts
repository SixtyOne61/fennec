// Code navigation from the symbol index: go to definition (F12, Ctrl+click)
// and the includes of a file. The text analysis is in `codeText.ts`; the
// actions talk to Rust (`index_*` commands) and are imported only when the
// `index` module is on and the user navigates.
import { identifierAt, includeAt, isCSharp } from "./codeText";
import { definitionTarget } from "./definitionTarget";
import { toAbsolute } from "./fileTree";
import { t } from "./i18n.svelte";
import { api, type IndexSymbol } from "./ipc";
import { app, closeModal, navigate, openModal, projectRoot, toast, viewerCursor, type LocationItem } from "./state.svelte";
import { activeTab } from "./viewerTabs";

function open(c: IndexSymbol) {
  // The index counts columns from 0, the viewer from 1.
  navigate(c.absolute, c.line, c.column + 1);
}

/**
 * Go to the definition of what is at `column` of `lineText` (line `line`,
 * from 1) in the file `path` (absolute): an `#include` opens its file, a
 * local variable or parameter jumps to its declaration, any other identifier
 * jumps to its best definition in the index (from a definition, to its
 * declaration), or shows the candidates when it cannot choose.
 */
export async function goToDefinition(path: string, line: number, lineText: string, column: number) {
  const include = isCSharp(path) ? null : includeAt(lineText);
  if (include) {
    const found = await api.indexResolveInclude(path, include);
    if (found) navigate(found);
    else toast({ severity: "info", title: t("codeNav.includeNotFound", { path: include }), message: "" });
    return;
  }
  const id = identifierAt(lineText, column, isCSharp(path));
  if (!id) return;
  // The index holds no locals: look at the file itself first.
  const local = await api.indexLocalDeclaration(path, id.name, line, column);
  if (local) {
    navigate(path, local.line, local.column + 1);
    return;
  }
  const found = await api.indexDefinitions(path, id.name, id.qualifier);
  if (!found) {
    toast({ severity: "info", title: t("codeNav.indexOff"), message: "" });
    return;
  }
  if (found.candidates.length === 0) {
    toast({ severity: "info", title: t("codeNav.notFound", { name: id.name }), message: "" });
    return;
  }
  const target = definitionTarget(found, path, line);
  if (target.kind === "jump") open(target.symbol);
  else openModal({ kind: "definitionPicker", name: id.name, candidates: target.candidates });
}

/** F12: go to the definition of what the cursor is on in the viewer. */
export async function goToDefinitionAtCursor() {
  const c = viewerCursor();
  if (c) await goToDefinition(c.path, c.line, c.lineText, c.column);
}

/**
 * Lists where the identifier at `column` of `lineText` is written, in the
 * Search view: the index holds no references (ADR-0005), so this is the text
 * search on the whole word, config files and shaders included.
 */
export async function findUsages(path: string, lineText: string, column: number) {
  const id = identifierAt(lineText, column, isCSharp(path));
  if (!id) {
    toast({ severity: "info", title: t("codeNav.noIdentifier"), message: "" });
    return;
  }
  const { search, runSearch } = await import("./search.svelte");
  app.layout.searchMode = "text";
  Object.assign(search, { query: id.name, wholeWord: true, matchCase: true, regex: false, include: "", exclude: "" });
  app.layout.sidebarVisible = true;
  app.layout.sidebarView = "search";
  await runSearch();
}

/** Shift+F12: the usages of what the cursor is on in the viewer. */
export async function findUsagesAtCursor() {
  const c = viewerCursor();
  if (c) await findUsages(c.path, c.lineText, c.column);
}

/** A candidate of the picker was chosen. */
export function openCandidate(c: IndexSymbol) {
  closeModal("definitionPicker");
  open(c);
}

/** The file shown in the viewer. */
function activeFile(): string | null {
  return activeTab(app.viewerTabs)?.path ?? null;
}

/** Alt+O: from a header to its source file and back; asks when there are several. */
export async function toggleHeaderSource() {
  const file = activeFile();
  if (!file) return;
  const found = await api.indexCounterparts(file);
  if (found.length === 0) {
    toast({ severity: "info", title: t("codeNav.noCounterpart"), message: "" });
  } else if (found.length === 1) {
    navigate(toAbsolute(projectRoot() ?? "", found[0]));
  } else {
    openModal({
      kind: "locationPicker",
      label: t("codeNav.counterpartsLabel"),
      items: found.map((path) => ({ path, line: null, detail: "" })),
    });
  }
}

/** Lists the `#include` lines that mean the active file. */
export async function whoIncludes() {
  const file = activeFile();
  if (!file) return;
  const found = await api.indexWhoIncludes(file);
  if (!found) {
    toast({ severity: "info", title: t("codeNav.indexOff"), message: "" });
  } else if (found.length === 0) {
    toast({ severity: "info", title: t("codeNav.noIncluder"), message: "" });
  } else {
    openModal({
      kind: "locationPicker",
      label: t("codeNav.whoIncludesLabel", { count: found.length }),
      items: found.map((r) => ({ path: r.path, line: r.line, detail: r.include })),
    });
  }
}

/** A row of the location picker was chosen. */
export function openLocation(item: LocationItem) {
  closeModal("locationPicker");
  navigate(toAbsolute(projectRoot() ?? "", item.path), item.line);
}

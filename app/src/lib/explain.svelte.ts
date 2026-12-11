// The explanation of the AI panel: sends requests, follows the `ai-explain`
// events. Loaded with import() only once the module's explanations are on.
import { listen } from "@tauri-apps/api/event";
import { copyText, type CopyAnchor } from "./clipboard";
import { IDLE, answerMarkdown, apply, begin, citationPath, failed, isBusy, offer, stopping, waitingModel, type ExplainState } from "./explain";
import { problemText, viewerTargets } from "./explainEntries";
import { language } from "./i18n.svelte";
import { api, type ExplainEvent, type ExplainTarget } from "./ipc";
import { app, moduleEnabled, navigate, problems, projectRoot, viewerCursor } from "./state.svelte";
import { activeTab } from "./viewerTabs";

/** The answer being shown. Replaced by each request, emptied when the project closes. */
export const explanation = $state({ s: IDLE as ExplainState });

let nextId = 1;
let listening: Promise<void> | null = null;

/** Starts following the events (idempotent). */
function follow(): Promise<void> {
  listening ??= listen<ExplainEvent>("ai-explain", (e) => {
    explanation.s = apply(explanation.s, e.payload);
  }).then(
    () => {},
    (e) => {
      listening = null;
      throw e;
    },
  );
  return listening;
}

/** Whether the panel can be used: the `ai` module on with its Explanations option. */
export function explanationsOn(): boolean {
  if (!moduleEnabled("ai")) return false;
  return app.modules.find((m) => m.manifest.id === "ai")?.values["explanations"] === true;
}

/**
 * Whether the "Explain" entries show: the `ai` module on, and a project with
 * its index (the context comes from it). The Explanations option may be off:
 * the panel then offers to turn it on.
 */
export function explainAvailable(): boolean {
  return moduleEnabled("ai") && app.index != null;
}

/** The custom endpoint setting of the `ai` module ("" when unset). */
export function customEndpoint(): string {
  const v = app.modules.find((m) => m.manifest.id === "ai")?.values["custom_endpoint"];
  return typeof v === "string" ? v : "";
}

/** Explains `target` in the panel (opens it); a new request replaces the answer. */
export async function explainTarget(target: ExplainTarget): Promise<void> {
  const id = nextId++;
  app.layout.aiPanelOpen = true;
  if (!explanationsOn()) {
    explanation.s = offer(id, target);
    return;
  }
  explanation.s = begin(id, target);
  try {
    await follow();
    await api.ai.explain(id, target, language());
  } catch (e) {
    explanation.s = failed(explanation.s, e instanceof Error ? e.message : String(e));
  }
}

/**
 * The panel's "Download the explanation model" (or "Turn on explanations"
 * with a custom endpoint): checks the option, which downloads the model; the
 * panel sends the request again once it is ready (`resumeWhenReady`).
 */
export async function enableExplanations(): Promise<void> {
  const ai = app.modules.find((m) => m.manifest.id === "ai");
  if (!ai || explanation.s.status !== "off") return;
  explanation.s = waitingModel(explanation.s);
  try {
    ai.values["explanations"] = await api.setModuleSetting("ai", "explanations", true);
  } catch (e) {
    explanation.s = failed(explanation.s, e instanceof Error ? e.message : String(e));
  }
}

/** Called by the panel when the model is ready: the waiting request goes. */
export function resumeWhenReady(): void {
  const s = explanation.s;
  if (s.status === "waitingModel" && s.target && explanationsOn()) void explainTarget(s.target);
}

// ------------------------------------------------- palette commands

/** Whether engine headers are attached to the index (they can be explained then). */
export function engineAttached(): boolean {
  return app.index?.engine != null;
}

/** The selection, symbol and file targets of the viewer's cursor, if any. */
function cursorTargets(): ExplainTarget[] {
  const engine = engineAttached();
  const c = viewerCursor();
  if (c) return viewerTargets(projectRoot(), c.path, c.line, { selection: c.selection, engine });
  const tab = activeTab(app.viewerTabs);
  return tab ? viewerTargets(projectRoot(), tab.path, tab.line ?? 1, { engine }) : [];
}

/** What `explain_symbol` explains: the selection when there is one, else the symbol at the cursor. */
function selectionOrSymbol(): ExplainTarget | undefined {
  const targets = cursorTargets();
  return targets.find((t) => t.kind === "selection") ?? targets.find((t) => t.kind === "symbol");
}

export function canExplainSymbol(): boolean {
  return explainAvailable() && selectionOrSymbol() != null;
}

export function canExplainFile(): boolean {
  return explainAvailable() && cursorTargets().some((t) => t.kind === "file");
}

/** Palette "Ask the project...": semantic search on (prepared or not: the view offers it). */
export function canAskProject(): boolean {
  return explainAvailable() && app.semantic != null;
}

export function canExplainProblem(): boolean {
  return explainAvailable() && app.selectedProblem != null && problems.has(app.selectedProblem);
}

/** Palette and Ctrl+Alt+E: the selection, else the symbol at the cursor (or the one around it). */
export function explainSymbolAtCursor(): void {
  const t = selectionOrSymbol();
  if (t) void explainTarget(t);
}

/** Palette: the file in the viewer. */
export function explainActiveFile(): void {
  const t = cursorTargets().find((t) => t.kind === "file");
  if (t) void explainTarget(t);
}

/** Palette: the problem selected in Problems. */
export function explainSelectedProblem(): void {
  const p = app.selectedProblem != null ? problems.get(app.selectedProblem) : undefined;
  if (p) void explainTarget({ kind: "error", message: problemText(p) });
}

/** A `file:line` cited in the answer: opens the viewer there (an `Engine/...` path in the engine). */
export function openCitation(file: string, line: number): void {
  const path = citationPath(file, projectRoot(), explanation.s.engineRoot);
  if (path) navigate(path, line, 0);
}

/** The panel's Copy: the answer as Markdown. */
export function copyAnswer(anchor?: CopyAnchor | null): void {
  void copyText(answerMarkdown(explanation.s), { anchor });
}

/** Stop: the answer stays as it is. */
export function stopExplanation(): void {
  explanation.s = stopping(explanation.s);
  void api.ai.explainCancel().catch(() => {});
}

/**
 * The panel's close button and "Show / hide the AI panel": closing stops an
 * answer being generated (it would go on unseen otherwise); what was written
 * stays, shown again when the panel opens.
 */
export function toggleAiPanel(): void {
  if (app.layout.aiPanelOpen) closeAiPanel();
  else app.layout.aiPanelOpen = true;
}

export function closeAiPanel(): void {
  if (isBusy(explanation.s)) stopExplanation();
  app.layout.aiPanelOpen = false;
}

/** Nothing is kept: a project closed, or another one opened. */
export function resetExplanation(): void {
  if (explanation.s.status === "starting" || explanation.s.status === "generating") void api.ai.explainCancel().catch(() => {});
  explanation.s = IDLE;
}

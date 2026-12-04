// The explanation of the AI panel: sends requests, follows the `ai-explain`
// events. Loaded with import() only once the module's explanations are on.
import { listen } from "@tauri-apps/api/event";
import { IDLE, apply, begin, failed, stopping, type ExplainState } from "./explain";
import { language } from "./i18n.svelte";
import { api, type ExplainEvent, type ExplainTarget } from "./ipc";
import { app, moduleEnabled } from "./state.svelte";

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

/** Explains `target` in the panel (opens it); a new request replaces the answer. */
export async function explainTarget(target: ExplainTarget): Promise<void> {
  const id = nextId++;
  app.layout.aiPanelOpen = true;
  explanation.s = begin(id, target);
  try {
    await follow();
    await api.ai.explain(id, target, language());
  } catch (e) {
    explanation.s = failed(explanation.s, e instanceof Error ? e.message : String(e));
  }
}

/** Stop: the answer stays as it is. */
export function stopExplanation(): void {
  explanation.s = stopping(explanation.s);
  void api.ai.explainCancel().catch(() => {});
}

/** Nothing is kept: a project closed, or another one opened. */
export function resetExplanation(): void {
  if (explanation.s.status === "starting" || explanation.s.status === "generating") void api.ai.explainCancel().catch(() => {});
  explanation.s = IDLE;
}

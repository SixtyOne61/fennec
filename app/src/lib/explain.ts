// State of the AI panel's explanation: pure functions over the `ai-explain`
// events, so the states (starting, generating, stopped, error...) are tested
// without the UI. One answer at a time, no history.
import type { ExplainEvent, ExplainTarget } from "./ipc";

export type ExplainStatus =
  /** Nothing asked yet. */
  | "idle"
  /** Asked: building the context, loading the model, waiting for the first token. */
  | "starting"
  | "generating"
  | "done"
  /** The user pressed Stop (or the server was unloaded): what came is kept. */
  | "stopped"
  | "error";

export type ExplainErrorCode = Extract<ExplainEvent, { event: "error" }>["code"];

export interface ExplainState {
  /** Id of the request; events of another id are ignored. */
  id: number;
  status: ExplainStatus;
  kind: "symbol" | "file" | "error" | null;
  /** What is being explained. */
  title: string;
  /** The answer so far, Markdown. */
  text: string;
  /** The context was cut to fit the model's budget. */
  truncated: boolean;
  error: { code: ExplainErrorCode; message: string } | null;
}

export const IDLE: ExplainState = { id: 0, status: "idle", kind: null, title: "", text: "", truncated: false, error: null };

/** What the panel shows before the backend names the target. */
export function targetTitle(target: ExplainTarget): string {
  if (target.kind === "symbol") return `${target.file}:${target.line}`;
  if (target.kind === "file") return target.file;
  return target.message.trim().split("\n")[0].slice(0, 100);
}

/** A request was sent: the previous answer is replaced. */
export function begin(id: number, target: ExplainTarget): ExplainState {
  return { ...IDLE, id, status: "starting", kind: target.kind, title: targetTitle(target) };
}

/** The user pressed Stop: shown at once, the backend confirms later. */
export function stopping(state: ExplainState): ExplainState {
  return state.status === "starting" || state.status === "generating" ? { ...state, status: "stopped" } : state;
}

/** A request that could not even be sent. */
export function failed(state: ExplainState, message: string): ExplainState {
  return { ...state, status: "error", error: { code: "failed", message } };
}

const FINAL: readonly ExplainStatus[] = ["done", "stopped", "error"];

export function apply(state: ExplainState, e: ExplainEvent): ExplainState {
  if (e.id !== state.id) return state;
  switch (e.event) {
    case "started":
      return { ...state, kind: e.kind, title: e.title, truncated: e.truncated };
    case "token":
      // After Stop, the last tokens still on their way are dropped.
      if (FINAL.includes(state.status)) return state;
      return { ...state, status: "generating", text: state.text + e.text };
    case "done":
      return state.status === "stopped" || state.status === "error" ? state : { ...state, status: "done" };
    case "cancelled":
      return state.status === "error" ? state : { ...state, status: "stopped" };
    case "error":
      return { ...state, status: "error", error: { code: e.code, message: e.message } };
  }
}

/** Waiting for the model to load: asked, nothing came yet, and the LLM process is starting. */
export function isLoadingModel(state: ExplainState, llmState: string | undefined): boolean {
  return state.status === "starting" && llmState === "loading";
}

/** Whether a request is in flight (the Stop button shows). */
export function isBusy(state: ExplainState): boolean {
  return state.status === "starting" || state.status === "generating";
}

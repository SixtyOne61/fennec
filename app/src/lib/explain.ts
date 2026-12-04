// State of the AI panel's explanation: pure functions over the `ai-explain`
// events, so the states (starting, generating, stopped, error...) are tested
// without the UI. One answer at a time, no history.
import { formatSize } from "./aiInstall";
import { toAbsolute } from "./fileTree";
import type { AiInstallStatus, ExplainEvent, ExplainKind, ExplainTarget } from "./ipc";

export type ExplainStatus =
  /** Nothing asked yet. */
  | "idle"
  /** Asked: building the context, loading the model, waiting for the first token. */
  | "starting"
  | "generating"
  | "done"
  /** The user pressed Stop (or the server was unloaded): what came is kept. */
  | "stopped"
  | "error"
  /** Asked while the Explanations option is off: the panel offers to turn it on. */
  | "off"
  /** The option was just turned on: waiting for its model, then the request is sent again. */
  | "waitingModel";

export type ExplainErrorCode = Extract<ExplainEvent, { event: "error" }>["code"];

export interface ExplainState {
  /** Id of the request; events of another id are ignored. */
  id: number;
  status: ExplainStatus;
  kind: ExplainKind | null;
  /** What is being explained. */
  title: string;
  /** The answer so far, Markdown. */
  text: string;
  /** The context was cut to fit the model's budget. */
  truncated: boolean;
  error: { code: ExplainErrorCode; message: string } | null;
  /** What was asked, to send it again once the option is on. */
  target: ExplainTarget | null;
  /** Where cited `Engine/...` paths are (the backend says it when it starts). */
  engineRoot: string | null;
}

export const IDLE: ExplainState = {
  id: 0,
  status: "idle",
  kind: null,
  title: "",
  text: "",
  truncated: false,
  error: null,
  target: null,
  engineRoot: null,
};

/** What the panel shows before the backend names the target. */
export function targetTitle(target: ExplainTarget): string {
  if (target.kind === "symbol") return `${target.file}:${target.line}`;
  if (target.kind === "file") return target.file;
  if (target.kind === "selection")
    return target.startLine === target.endLine ? `${target.file}:${target.startLine}` : `${target.file}:${target.startLine}-${target.endLine}`;
  const text = target.kind === "error" ? target.message : target.text;
  return text.trim().split("\n")[0].slice(0, 100);
}

/** A request was sent: the previous answer is replaced. */
export function begin(id: number, target: ExplainTarget): ExplainState {
  return { ...IDLE, id, status: "starting", kind: target.kind, title: targetTitle(target), target };
}

/** Asked with the option off: nothing is sent, the panel offers to turn it on. */
export function offer(id: number, target: ExplainTarget): ExplainState {
  return { ...IDLE, id, status: "off", kind: target.kind, title: targetTitle(target), target };
}

/** The option was turned on from the panel: the request waits for the model. */
export function waitingModel(state: ExplainState): ExplainState {
  return state.status === "off" ? { ...state, status: "waitingModel" } : state;
}

type T = (key: string, vars?: Record<string, string | number>) => string;

/**
 * The button of the `off` state: with a custom endpoint there is nothing to
 * download, so it only turns the option on; else it says what it downloads.
 */
export function offerLabel(customEndpoint: string, install: AiInstallStatus | null, t: T, locale?: string): string {
  if (customEndpoint.trim()) return t("explain.enable");
  const size = install?.features.find((f) => f.feature === "explanations")?.toDownload ?? 0;
  return size > 0 ? t("explain.download", { size: formatSize(size, t, locale) }) : t("explain.enable");
}

/** The model of the Explanations option is there (or a custom endpoint stands in for it). */
export function explanationsReady(install: AiInstallStatus | null): boolean {
  const f = install?.features.find((x) => x.feature === "explanations");
  return !!f && f.wanted && f.ready;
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
      return { ...state, kind: e.kind, title: e.title, truncated: e.truncated, engineRoot: e.engineRoot ?? null };
    case "token":
      // After Stop, the last tokens still on their way are dropped.
      if (FINAL.includes(state.status)) return state;
      return { ...state, status: "generating", text: state.text + e.text };
    case "done":
      return state.status === "stopped" || state.status === "error" ? state : { ...state, status: "done" };
    case "cancelled":
      return state.status === "error" ? state : { ...state, status: "stopped" };
    case "error":
      // The option was turned off meanwhile (or in another window): offer it again.
      if (e.code === "explanationsOff") return { ...state, status: "off", error: null };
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

/**
 * The absolute path of a `file:line` the answer cites: an `Engine/...` path
 * is under the engine root while the engine headers are attached, anything
 * else under the project. `null` when there is no root to read it from.
 */
export function citationPath(file: string, projectRoot: string | null, engineRoot: string | null): string | null {
  if (engineRoot && /^engine[\\/]/i.test(file)) return toAbsolute(engineRoot, file);
  return projectRoot ? toAbsolute(projectRoot, file) : null;
}

/** The answer as Markdown, for the clipboard: what is explained, then the answer. */
export function answerMarkdown(state: ExplainState): string {
  const head = state.title ? `**${state.title}**\n\n` : "";
  return `${head}${state.text.trim()}\n`;
}

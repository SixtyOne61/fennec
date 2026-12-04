// What the Search view shows in Semantic mode: pure, so it is unit tested.

import { formatEta, semanticLabel } from "./aiInstall";
import type { AiRuntimeState, SemanticHit, SemanticStatus } from "./ipc";

type T = (key: string, vars?: Record<string, string | number>) => string;

export type SearchMode = "text" | "semantic";
export const SEARCH_MODES: readonly SearchMode[] = ["text", "semantic"];

/** Chunks per index symbol and chunks embedded per second, measured on
 * Powerz (ticket 06: 61,283 chunks for 147,134 symbols in 611 s). */
const CHUNKS_PER_SYMBOL = 0.42;
const CHUNKS_PER_SECOND = 100;

/** Expected time of a first pass, from the size of the index. */
export function prepareEstimate(symbols: number, t: T): string | null {
  if (!(symbols > 0)) return null;
  return formatEta((symbols * CHUNKS_PER_SYMBOL) / CHUNKS_PER_SECOND, t);
}

/** The mode the view uses: Semantic only while semantic search is on. */
export function effectiveMode(saved: SearchMode, semantic: SemanticStatus | null): SearchMode {
  return saved === "semantic" && semantic != null ? "semantic" : "text";
}

/** Above the results: an offer to prepare, or the first pass in progress. */
export type SemanticBanner =
  | { kind: "prepare"; estimate: string | null; error?: string }
  | { kind: "progress"; text: string }
  | null;

export function semanticBanner(status: SemanticStatus | null, symbols: number, t: T): SemanticBanner {
  if (!status || status.prepared) return null;
  if (status.state === "notPrepared" || status.state === "failed") {
    return { kind: "prepare", estimate: prepareEstimate(symbols, t), error: status.error };
  }
  const label = semanticLabel(status, t);
  return label ? { kind: "progress", text: label.text } : null;
}

/** A semantic query and its answer. */
export interface SemanticQuery {
  running: boolean;
  error: string | null;
  /** `null` until a query was answered. */
  hits: SemanticHit[] | null;
}

export type SemanticBody =
  | { kind: "loading" }
  | { kind: "searching" }
  | { kind: "error"; message: string }
  /** Nothing to search yet (not prepared, nothing embedded). */
  | { kind: "none" }
  /** Prepared (or partly), no query sent yet. */
  | { kind: "hint" }
  | { kind: "noResults" }
  | { kind: "results"; hits: SemanticHit[] };

export function semanticBody(query: SemanticQuery, status: SemanticStatus | null, runtime: AiRuntimeState | null): SemanticBody {
  if (query.running) return runtime?.state === "loading" ? { kind: "loading" } : { kind: "searching" };
  if (query.error) return { kind: "error", message: query.error };
  if (query.hits) return query.hits.length ? { kind: "results", hits: query.hits } : { kind: "noResults" };
  if (!status || (!status.prepared && status.chunks === 0)) return { kind: "none" };
  return { kind: "hint" };
}

/**
 * Chunks the backend gives the model for a question: the first ones of the
 * search, in its order (`fennec_ai::explain::QUESTION_PASSAGES`).
 */
export const QUESTION_PASSAGES = 10;

/**
 * The Ask button of Semantic mode (Ctrl+Enter): `ask` sends the question;
 * `prepare` while nothing is embedded and no pass runs (it starts the first
 * pass); `preparing` (disabled) while the first pass has embedded nothing
 * yet; `enable` while explanations are off: it asks anyway, the AI panel
 * offers to turn them on and sends the question once the model is ready.
 */
export type AskButton = "ask" | "prepare" | "preparing" | "enable";

export function askButton(status: SemanticStatus | null, explanationsOn: boolean): AskButton | null {
  if (!status) return null;
  if (!status.prepared && status.chunks === 0) {
    return status.state === "notPrepared" || status.state === "failed" ? "prepare" : "preparing";
  }
  return explanationsOn ? "ask" : "enable";
}

/** Whether the hit at `index` was given to the model: the query shown was a question. */
export function usedForAnswer(index: number, asked: boolean): boolean {
  return asked && index < QUESTION_PASSAGES;
}

/** "Source/Game/Hero.cpp:12". */
export function location(hit: SemanticHit): string {
  return `${hit.file}:${hit.line}`;
}

// Texts of the `ai` module install state: pure, so they are unit tested.

import type { AiFeature, AiInstallStatus, AiRuntimeState, SemanticStatus } from "./ipc";

type T = (key: string, vars?: Record<string, string | number>) => string;

/** "310 MB", "1.2 GB", in the UI language's number format. */
export function formatSize(bytes: number, t: T, locale?: string): string {
  const mb = bytes / 1_000_000;
  if (mb >= 1000) {
    return t("size.gb", { n: (mb / 1000).toLocaleString(locale, { maximumFractionDigits: 1 }) });
  }
  return t("size.mb", { n: Math.max(1, Math.round(mb)).toLocaleString(locale) });
}

/** Percentage of the download in progress, 0 to 100. */
export function percent(status: AiInstallStatus): number | null {
  const p = status.progress;
  if (!p || p.total <= 0) return null;
  return Math.min(100, Math.floor((p.done * 100) / p.total));
}

/**
 * The line under an option's checkbox: what checking it downloads, what
 * unchecking it frees, or that it is still missing (with the reason of a
 * failure).
 */
export function optionHint(status: AiInstallStatus, feature: AiFeature, t: T, locale?: string): string {
  const f = status.features.find((x) => x.feature === feature);
  if (!f) return "";
  if (!f.wanted) return f.toDownload > 0 ? t("ai.hint.downloads", { size: formatSize(f.toDownload, t, locale) }) : "";
  if (f.ready) return t("ai.hint.frees", { size: formatSize(f.frees, t, locale) });
  if (status.progress) return "";
  return t("ai.hint.missing", { size: formatSize(f.toDownload, t, locale) });
}

/**
 * Status bar text of the embedding server while its process exists (loading
 * or in memory, both can be stopped), or why it failed.
 */
export function runtimeLabel(
  state: AiRuntimeState | null,
  t: T,
): { text: string; error?: string; loading?: boolean; stoppable?: boolean } | null {
  if (state?.state === "loading") return { text: t("ai.runtime.loading"), loading: true, stoppable: true };
  if (state?.state === "ready") return { text: t("ai.runtime.ready"), stoppable: true };
  if (state?.state === "failed") return { text: t("ai.runtime.failed"), error: state.reason };
  return null;
}

/** Status bar text while something is downloaded or prepared, else null. */
export function statusLabel(status: AiInstallStatus | null, t: T): string | null {
  if (!status?.progress) return null;
  const step = status.progress.step;
  if (step === "extract") return t("ai.status.extracting");
  if (step === "verify") return t("ai.status.verifying");
  return t("ai.status.downloading", { percent: percent(status) ?? 0 });
}

/** "45 s", "12 min", "1 h 05 min". */
export function formatEta(seconds: number, t: T): string {
  if (seconds < 60) return t("duration.seconds", { n: Math.max(1, Math.round(seconds)) });
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return t("duration.minutes", { n: minutes });
  return t("duration.hours", { h: Math.floor(minutes / 60), m: String(minutes % 60).padStart(2, "0") });
}

/** What the status bar shows of semantic search, and what clicking does. */
export interface SemanticLabel {
  text: string;
  /** Work in progress (a spinner). */
  busy?: boolean;
  /** The item is a button that prepares (or retries) the first pass. */
  prepare?: boolean;
  /** A cancel button follows the text. */
  cancel?: boolean;
  error?: string;
}

export function semanticLabel(status: SemanticStatus | null, t: T): SemanticLabel | null {
  if (!status) return null;
  switch (status.state) {
    case "notPrepared":
      return { text: t("semantic.prepare"), prepare: true };
    case "failed":
      return { text: t("semantic.failed"), error: status.error, prepare: true };
    case "ready":
      return null;
    case "waiting":
      return { text: t("semantic.waiting"), busy: true, cancel: true };
    case "paused":
      return { text: t("semantic.paused"), cancel: true };
    case "needsModel":
      return { text: t("semantic.needsModel"), busy: true, cancel: true };
    case "running": {
      if (status.total === 0) return { text: t("semantic.comparing"), busy: true, cancel: true };
      const progress = t("semantic.running", { done: status.done.toLocaleString(), total: status.total.toLocaleString() });
      const text =
        status.etaSeconds == null ? progress : t("semantic.runningEta", { progress, eta: formatEta(status.etaSeconds, t) });
      return { text, busy: true, cancel: true };
    }
  }
}

// Texts of the `ai` module install state: pure, so they are unit tested.

import type { AiFeature, AiInstallStatus, AiRuntimeState } from "./ipc";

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

/** Status bar text of the embedding server: loading, or why it failed. */
export function runtimeLabel(state: AiRuntimeState | null, t: T): { text: string; error?: string } | null {
  if (state?.state === "loading") return { text: t("ai.runtime.loading") };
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

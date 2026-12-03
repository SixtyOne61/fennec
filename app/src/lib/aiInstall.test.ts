import { describe, expect, it } from "vitest";
import { formatSize, optionHint, percent, runtimeLabel, statusLabel } from "./aiInstall";
import type { AiInstallStatus } from "./ipc";

const t = (key: string, vars: Record<string, string | number> = {}) =>
  key + (Object.keys(vars).length ? " " + JSON.stringify(vars) : "");

function status(over: Partial<AiInstallStatus> = {}, sem: Partial<AiInstallStatus["features"][0]> = {}): AiInstallStatus {
  return {
    features: [
      { feature: "semantic_search", wanted: true, ready: false, frees: 0, toDownload: 349_016_306, ...sem },
      { feature: "explanations", wanted: false, ready: false, frees: 0, toDownload: 39_160_850 },
    ],
    progress: null,
    error: null,
    pendingDeletes: 0,
    ...over,
  };
}

describe("formatSize", () => {
  it("uses MB below a GB, GB with one decimal above", () => {
    expect(formatSize(309_855_456, t, "en")).toBe('size.mb {"n":"310"}');
    expect(formatSize(2_540_000_000, t, "en")).toBe('size.gb {"n":"2.5"}');
    expect(formatSize(10, t, "en")).toBe('size.mb {"n":"1"}');
  });
});

describe("optionHint", () => {
  it("tells what checking downloads", () => {
    expect(optionHint(status(), "explanations", t, "en")).toBe('ai.hint.downloads {"size":"size.mb {\\"n\\":\\"39\\"}"}');
  });
  it("tells what unchecking frees once ready", () => {
    const s = status({}, { ready: true, frees: 360_000_000, toDownload: 0 });
    expect(optionHint(s, "semantic_search", t, "en")).toBe('ai.hint.frees {"size":"size.mb {\\"n\\":\\"360\\"}"}');
  });
  it("tells what is missing, except while downloading", () => {
    expect(optionHint(status(), "semantic_search", t, "en")).toContain("ai.hint.missing");
    const busy = status({ progress: { asset: "x", done: 1, total: 2, step: "download" } });
    expect(optionHint(busy, "semantic_search", t, "en")).toBe("");
  });
});

describe("progress", () => {
  it("is a whole percentage of the run", () => {
    const s = status({ progress: { asset: "x", done: 1, total: 3, step: "download" } });
    expect(percent(s)).toBe(33);
    expect(statusLabel(s, t)).toBe('ai.status.downloading {"percent":33}');
    expect(statusLabel(status(), t)).toBeNull();
    expect(statusLabel(null, t)).toBeNull();
    const extracting = status({ progress: { asset: "x", done: 3, total: 3, step: "extract" } });
    expect(statusLabel(extracting, t)).toBe("ai.status.extracting");
  });
});

describe("runtimeLabel", () => {
  it("shows loading and failures only", () => {
    expect(runtimeLabel({ role: "embeddings", state: "loading" }, t)).toEqual({ text: "ai.runtime.loading" });
    expect(runtimeLabel({ role: "embeddings", state: "failed", reason: "exit code 3" }, t)).toEqual({
      text: "ai.runtime.failed",
      error: "exit code 3",
    });
    expect(runtimeLabel({ role: "embeddings", state: "ready" }, t)).toBeNull();
    expect(runtimeLabel(null, t)).toBeNull();
  });
});

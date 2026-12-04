import { describe, expect, it } from "vitest";
import { formatEta, formatSize, optionHint, percent, runtimeLabel, semanticLabel, statusLabel } from "./aiInstall";
import type { AiInstallStatus, SemanticStatus } from "./ipc";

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
  it("shows the model while it is in memory, and failures", () => {
    expect(runtimeLabel({ role: "embeddings", state: "loading" }, t)).toEqual({
      text: "ai.runtime.loading",
      loading: true,
      stoppable: true,
    });
    expect(runtimeLabel({ role: "embeddings", state: "ready" }, t)).toEqual({
      text: "ai.runtime.ready",
      stoppable: true,
    });
    expect(runtimeLabel({ role: "embeddings", state: "failed", reason: "exit code 3" }, t)).toEqual({
      text: "ai.runtime.failed",
      error: "exit code 3",
    });
    expect(runtimeLabel({ role: "embeddings", state: "stopped" }, t)).toBeNull();
    expect(runtimeLabel(null, t)).toBeNull();
  });
});

describe("formatEta", () => {
  it("uses seconds, minutes, then hours and minutes", () => {
    expect(formatEta(0.2, t)).toBe('duration.seconds {"n":1}');
    expect(formatEta(59, t)).toBe('duration.seconds {"n":59}');
    expect(formatEta(600, t)).toBe('duration.minutes {"n":10}');
    expect(formatEta(3900, t)).toBe('duration.hours {"h":1,"m":"05"}');
  });
});

describe("semanticLabel", () => {
  const sem = (over: Partial<SemanticStatus>): SemanticStatus => ({
    state: "ready",
    prepared: true,
    done: 0,
    total: 0,
    chunks: 0,
    ...over,
  });

  it("offers to prepare, and to retry after a failure", () => {
    expect(semanticLabel(null, t)).toBeNull();
    expect(semanticLabel(sem({ state: "notPrepared", prepared: false }), t)).toEqual({ text: "semantic.prepare", prepare: true });
    expect(semanticLabel(sem({ state: "failed", error: "boom" }), t)).toEqual({
      text: "semantic.failed",
      error: "boom",
      prepare: true,
    });
  });

  it("shows nothing once up to date", () => {
    expect(semanticLabel(sem({}), t)).toBeNull();
  });

  it("shows progress, then the time left, with a cancel button", () => {
    expect(semanticLabel(sem({ state: "running" }), t)).toEqual({ text: "semantic.comparing", busy: true, cancel: true });
    const running = semanticLabel(sem({ state: "running", done: 64, total: 1000 }), t);
    expect(running?.text).toBe('semantic.running {"done":"64","total":"1,000"}'.replace("1,000", (1000).toLocaleString()));
    expect(running?.cancel).toBe(true);
    const eta = semanticLabel(sem({ state: "running", done: 64, total: 1000, etaSeconds: 120 }), t);
    expect(eta?.text).toContain("semantic.runningEta");
    expect(eta?.text).toContain("duration.minutes");
    expect(semanticLabel(sem({ state: "paused" }), t)).toEqual({ text: "semantic.paused", cancel: true });
  });
});

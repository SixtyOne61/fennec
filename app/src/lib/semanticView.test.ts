import { describe, expect, it } from "vitest";
import type { SemanticHit, SemanticStatus } from "./ipc";
import {
  QUESTION_PASSAGES,
  askButton,
  effectiveMode,
  location,
  prepareEstimate,
  semanticBanner,
  semanticBody,
  usedForAnswer,
  type SemanticQuery,
} from "./semanticView";

const t = (key: string, vars: Record<string, string | number> = {}) =>
  key + (Object.keys(vars).length ? " " + JSON.stringify(vars) : "");

const status = (over: Partial<SemanticStatus> = {}): SemanticStatus => ({
  state: "ready",
  prepared: true,
  done: 0,
  total: 0,
  chunks: 1000,
  ...over,
});

const hit: SemanticHit = {
  file: "Source/Game/Hero.cpp",
  line: 12,
  endLine: 20,
  name: "AHero::Jump",
  kind: "method",
  score: 0.61,
  excerpt: ["// Makes the hero jump.", "void AHero::Jump()"],
};

const idle: SemanticQuery = { running: false, error: null, hits: null };

describe("effectiveMode (the switch)", () => {
  it("is semantic only while semantic search is on", () => {
    expect(effectiveMode("semantic", status())).toBe("semantic");
    expect(effectiveMode("semantic", null)).toBe("text");
    expect(effectiveMode("text", status())).toBe("text");
  });
});

describe("askButton (Ask, Ctrl+Enter)", () => {
  it("is hidden while semantic search is off", () => {
    expect(askButton(null, true)).toBeNull();
  });

  it("asks once something is embedded and explanations are on", () => {
    expect(askButton(status(), true)).toBe("ask");
    // A first pass under way already answers from what it embedded.
    expect(askButton(status({ state: "running", prepared: false, chunks: 300 }), true)).toBe("ask");
  });

  it("offers what is missing", () => {
    expect(askButton(status(), false)).toBe("enable");
    expect(askButton(status({ state: "notPrepared", prepared: false, chunks: 0 }), true)).toBe("prepare");
    expect(askButton(status({ state: "failed", prepared: false, chunks: 0 }), false)).toBe("prepare");
    expect(askButton(status({ state: "running", prepared: false, chunks: 0 }), true)).toBe("preparing");
    expect(askButton(status({ state: "needsModel", prepared: false, chunks: 0 }), true)).toBe("preparing");
  });
});

describe("usedForAnswer", () => {
  it("marks the first hits of a question only", () => {
    expect(usedForAnswer(0, true)).toBe(true);
    expect(usedForAnswer(QUESTION_PASSAGES - 1, true)).toBe(true);
    expect(usedForAnswer(QUESTION_PASSAGES, true)).toBe(false);
    expect(usedForAnswer(0, false)).toBe(false);
  });
});

describe("prepareEstimate", () => {
  it("estimates from the index size", () => {
    // Powerz: 147,134 symbols, about 10 minutes.
    expect(prepareEstimate(147_134, t)).toBe('duration.minutes {"n":10}');
    expect(prepareEstimate(0, t)).toBeNull();
  });
});

describe("semanticBanner", () => {
  it("offers to prepare, with the expected time", () => {
    expect(semanticBanner(status({ state: "notPrepared", prepared: false, chunks: 0 }), 147_134, t)).toEqual({
      kind: "prepare",
      estimate: 'duration.minutes {"n":10}',
      error: undefined,
    });
  });

  it("shows the error of a failed first pass with the offer", () => {
    const b = semanticBanner(status({ state: "failed", prepared: false, error: "boom" }), 0, t);
    expect(b).toEqual({ kind: "prepare", estimate: null, error: "boom" });
  });

  it("shows the progress of the first pass", () => {
    const b = semanticBanner(status({ state: "running", prepared: false, done: 32, total: 100 }), 0, t);
    expect(b?.kind).toBe("progress");
  });

  it("shows nothing once prepared, even while updating", () => {
    expect(semanticBanner(status(), 0, t)).toBeNull();
    expect(semanticBanner(status({ state: "running", done: 3, total: 9 }), 0, t)).toBeNull();
    expect(semanticBanner(null, 0, t)).toBeNull();
  });
});

describe("semanticBody", () => {
  it("is empty before preparing, a hint once there is something to search", () => {
    expect(semanticBody(idle, status({ state: "notPrepared", prepared: false, chunks: 0 }), null)).toEqual({ kind: "none" });
    expect(semanticBody(idle, status({ state: "running", prepared: false, chunks: 2048 }), null)).toEqual({ kind: "hint" });
    expect(semanticBody(idle, status(), null)).toEqual({ kind: "hint" });
  });

  it("says when the model loads", () => {
    const running = { ...idle, running: true };
    expect(semanticBody(running, status(), { role: "embeddings", state: "loading" })).toEqual({ kind: "loading" });
    expect(semanticBody(running, status(), { role: "embeddings", state: "ready" })).toEqual({ kind: "searching" });
  });

  it("shows runtime errors", () => {
    expect(semanticBody({ ...idle, error: "the AI model is not downloaded" }, status(), null)).toEqual({
      kind: "error",
      message: "the AI model is not downloaded",
    });
  });

  it("shows results, or that there are none", () => {
    expect(semanticBody({ ...idle, hits: [hit] }, status(), null)).toEqual({ kind: "results", hits: [hit] });
    expect(semanticBody({ ...idle, hits: [] }, status(), null)).toEqual({ kind: "noResults" });
  });
});

describe("location", () => {
  it("is file:line", () => {
    expect(location(hit)).toBe("Source/Game/Hero.cpp:12");
  });
});

import { describe, expect, it } from "vitest";
import { AGENT_TEMPLATES, agentConfigured, agentTemplate, agentViewerTarget, problemLocation } from "./agent";
import { viewerTargets } from "./explainEntries";
import type { Problem } from "./ipc";

const problem = (location: Problem["diagnostic"]["location"]): Problem => ({
  id: 3,
  source: "build",
  count: 1,
  first_seen: 0,
  last_seen: 0,
  diagnostic: { severity: "error", code: null, message: "boom", location, category: null, assets: [], details: [] },
});

describe("external agent setting", () => {
  it("is off with no preset or a blank custom command", () => {
    expect(agentConfigured(null)).toBe(false);
    expect(agentConfigured(undefined)).toBe(false);
    expect(agentConfigured({ preset: "none", command: "claude" })).toBe(false);
    expect(agentConfigured({ preset: "custom", command: "   " })).toBe(false);
  });

  it("is on with a preset or a custom command", () => {
    expect(agentConfigured({ preset: "claude", command: "" })).toBe(true);
    expect(agentConfigured({ preset: "codex", command: "" })).toBe(true);
    expect(agentConfigured({ preset: "custom", command: "aider --message-file {contextFile}" })).toBe(true);
  });

  it("shows the template it runs", () => {
    expect(agentTemplate({ preset: "claude", command: "x" })).toBe(AGENT_TEMPLATES.claude);
    expect(agentTemplate({ preset: "codex", command: "" })).toBe('codex "Read {contextFile} and help me with it."');
    expect(agentTemplate({ preset: "custom", command: "my-agent {file}" })).toBe("my-agent {file}");
    expect(agentTemplate({ preset: "none", command: "my-agent" })).toBeNull();
  });
});

describe("what is handed off", () => {
  it("passes a problem's location for {file} and {line}", () => {
    expect(problemLocation(problem({ file: String.raw`C:\Game\Source\A.cpp`, line: 12, column: 5 }))).toEqual({
      file: String.raw`C:\Game\Source\A.cpp`,
      line: 12,
    });
    expect(problemLocation(problem(null))).toBeNull();
    expect(problemLocation(undefined)).toBeNull();
  });

  it("hands off the selection, else the symbol, never a file alone", () => {
    const root = String.raw`C:\Game`;
    const cpp = String.raw`C:\Game\Source\A.cpp`;
    const selection = { startLine: 3, endLine: 9 };
    expect(agentViewerTarget(viewerTargets(root, cpp, 5, { selection }))).toEqual({ kind: "selection", file: "Source/A.cpp", startLine: 3, endLine: 9 });
    expect(agentViewerTarget(viewerTargets(root, cpp, 5))).toEqual({ kind: "symbol", file: "Source/A.cpp", line: 5 });
    expect(agentViewerTarget(viewerTargets(root, String.raw`C:\Game\README.md`, 1))).toBeUndefined();
    expect(agentViewerTarget([])).toBeUndefined();
  });
});

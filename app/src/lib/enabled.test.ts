import { describe, expect, it } from "vitest";
import { RULES, type ActionState } from "./enabled";
import { en } from "../locales/en";
import { fr } from "../locales/fr";

const idle: ActionState = {
  hasProject: true,
  unreal: true,
  hasRunModes: true,
  building: false,
  running: false,
  launching: false,
  editorRunning: false,
  liveCoding: false,
  debugModule: true,
  debugPhase: "none",
};

const dotnet: ActionState = { ...idle, unreal: false, debugModule: false };

const reason = (id: string, s: Partial<ActionState> = {}, base = idle) => RULES[id]({ ...base, ...s });

describe("RULES", () => {
  it("enables the build actions when nothing runs, not during a build or a launch", () => {
    for (const id of ["build", "rebuild", "clean"]) {
      expect(reason(id)).toBeNull();
      expect(reason(id, { building: true })).toBe("reason.buildRunning");
      expect(reason(id, { launching: true })).toBe("reason.launching");
      expect(reason(id, { hasProject: false })).toBe("reason.noProject");
    }
  });

  it("Play: not during a build or a launch", () => {
    for (const id of ["play", "run_without_build"]) {
      expect(reason(id)).toBeNull();
      expect(reason(id, { building: true })).toBe("reason.buildRunning");
      expect(reason(id, { launching: true })).toBe("reason.launching");
      expect(reason(id, { hasRunModes: false })).toBe("reason.noRunMode");
    }
  });

  it("Play while the Unreal editor runs brings it to the front: allowed", () => {
    expect(reason("play", { running: true, editorRunning: true })).toBeNull();
  });

  it("a .NET Run that runs blocks Play", () => {
    expect(reason("play", {}, dotnet)).toBeNull();
    expect(reason("play", { running: true }, dotnet)).toBe("reason.runRunning");
    expect(reason("run_without_build", { running: true }, dotnet)).toBe("reason.runRunning");
  });

  it("Stop applies to what Fennec started, not to an ending session", () => {
    expect(reason("stop")).toBe("reason.nothingRunning");
    expect(reason("stop", { building: true })).toBeNull();
    expect(reason("stop", { running: true })).toBeNull();
    expect(reason("stop", { debugPhase: "running" })).toBeNull();
    expect(reason("stop", { debugPhase: "starting" })).toBeNull();
    expect(reason("stop", { debugPhase: "ending" })).toBe("reason.debugEnding");
  });

  it("Debug: Unreal, the module on, nothing running", () => {
    expect(reason("debug")).toBeNull();
    expect(reason("debug", {}, dotnet)).toBe("reason.unrealOnly");
    expect(reason("debug", { debugModule: false })).toBe("reason.debugModuleOff");
    expect(reason("debug", { building: true })).toBe("reason.buildRunning");
    expect(reason("debug", { running: true })).toBe("reason.runRunning");
    expect(reason("debug", { debugPhase: "paused" })).toBe("reason.debugActive");
  });

  it("Attach: allowed while a Play runs, not during a session", () => {
    expect(reason("debug_attach", { running: true })).toBeNull();
    expect(reason("debug_attach", { debugPhase: "running" })).toBe("reason.debugActive");
    expect(reason("debug_attach", { debugModule: false })).toBe("reason.debugModuleOff");
  });

  it("enables the execution controls that apply in each phase", () => {
    const enabled = (phase: ActionState["debugPhase"]) =>
      ["debug_continue", "debug_pause", "debug_step_over", "debug_step_into", "debug_step_out"].filter((id) => reason(id, { debugPhase: phase }) == null);
    expect(enabled("paused")).toEqual(["debug_continue", "debug_step_over", "debug_step_into", "debug_step_out"]);
    expect(enabled("running")).toEqual(["debug_pause"]);
    for (const phase of ["none", "starting", "ending"] as const) expect(enabled(phase)).toEqual([]);
  });

  it("Unreal tools: focus needs the editor, regenerate and deep clean wait for the build", () => {
    expect(reason("unreal_focus_editor")).toBe("reason.editorNotRunning");
    expect(reason("unreal_focus_editor", { editorRunning: true })).toBeNull();
    expect(reason("unreal_focus_editor", { editorRunning: true }, dotnet)).toBe("reason.unrealOnly");
    for (const id of ["unreal_regenerate", "unreal_deep_clean"]) {
      expect(reason(id)).toBeNull();
      expect(reason(id, { building: true })).toBe("reason.buildRunning");
    }
    expect(reason("unreal_live_coding")).toBeNull();
    expect(reason("unreal_live_coding", { liveCoding: true })).toBe("reason.liveCodingCompiling");
  });

  it("every reason is translated", () => {
    const states: Partial<ActionState>[] = [
      { hasProject: false },
      { hasRunModes: false },
      { building: true },
      { launching: true },
      { running: true },
      { liveCoding: true },
      { debugModule: false },
      { debugPhase: "paused" },
      { debugPhase: "ending" },
      { unreal: false },
      {},
    ];
    const keys = new Set<string>();
    for (const rule of Object.values(RULES)) for (const s of states) keys.add(rule({ ...idle, ...s }) ?? "");
    keys.delete("");
    for (const k of keys) {
      expect(en).toHaveProperty([k]);
      expect(fr).toHaveProperty([k]);
    }
  });
});

import { describe, expect, it } from "vitest";
import { closeEffects, type CloseState } from "./closeProject";

const idle: CloseState = { building: false, running: false, launching: false, debugPhase: "none", debugAttached: false };

describe("closeEffects", () => {
  it("is empty when nothing runs: the project closes at once", () => {
    expect(closeEffects(idle)).toEqual([]);
  });

  it("stops a build", () => {
    expect(closeEffects({ ...idle, building: true })).toEqual(["build"]);
  });

  it("abandons a Play being launched", () => {
    expect(closeEffects({ ...idle, launching: true })).toEqual(["launch"]);
  });

  it("ends a launched debug session, in every phase", () => {
    for (const debugPhase of ["starting", "running", "paused", "ending"] as const) {
      expect(closeEffects({ ...idle, debugPhase })).toEqual(["debugLaunched"]);
    }
  });

  it("detaches an attached session", () => {
    expect(closeEffects({ ...idle, debugPhase: "running", debugAttached: true })).toEqual(["debugAttached"]);
  });

  it("ignores a stale attached flag without a session", () => {
    expect(closeEffects({ ...idle, debugAttached: true })).toEqual([]);
  });

  it("says a run started by Fennec keeps running", () => {
    expect(closeEffects({ ...idle, running: true })).toEqual(["runKept"]);
  });

  it("lists everything, build first", () => {
    expect(closeEffects({ building: true, running: true, launching: true, debugPhase: "paused", debugAttached: false })).toEqual([
      "build",
      "launch",
      "debugLaunched",
      "runKept",
    ]);
  });
});

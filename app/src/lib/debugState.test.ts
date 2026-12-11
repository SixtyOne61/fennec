import { describe, expect, it } from "vitest";
import {
  endedError,
  EMPTY_DEBUG,
  betterDebugConfiguration,
  breakpointsOf,
  canHaveBreakpoints,
  canOpenFrame,
  frameFileLine,
  hasMoreFrames,
  highlightedLocation,
  selectFrame,
  selectedFrame,
  stackRows,
  stackText,
  withStackPage,
  fromStatus,
  gutterMarks,
  reduce,
  sessionLabel,
  stopReason,
  stopShow,
  symbolsNoticeKeys,
  toggledLines,
  type DebugEvent,
  type DebugView,
} from "./debugState";
import type { DebugFrame, DebugFrameOrigin } from "./ipc";

const bp = (line: number, verified = false) => ({ line, verified, boundLine: verified ? line : null, message: null });

describe("debug state", () => {
  it("follows a session from start to end", () => {
    let v = EMPTY_DEBUG;
    const events: DebugEvent[] = [
      { type: "debugState", phase: "starting", attached: false },
      { type: "debugState", phase: "running", attached: false },
      { type: "debugState", phase: "paused", attached: false },
      {
        type: "debugStopped",
        stop: 3,
        threadId: 7,
        reason: "breakpoint",
        description: null,
        text: null,
        location: { path: "C:/P/A.cpp", line: 12, frame: 0 },
        stack: null,
      },
    ];
    for (const e of events) v = reduce(v, e);
    expect(v.phase).toBe("paused");
    expect(v.stop).toEqual({
      seq: 3,
      threadId: 7,
      reason: "breakpoint",
      description: null,
      text: null,
      location: { path: "C:/P/A.cpp", line: 12, frame: 0 },
      frames: [],
      totalFrames: 0,
      selected: 0,
    });
    v = reduce(v, { type: "debugState", phase: "running", attached: false });
    expect(v.stop).toBeNull();
    v = reduce(v, { type: "debugEnded", exitCode: 0, detached: false, error: null, accessDenied: false });
    expect(v.phase).toBe("none");
  });

  it("keeps breakpoints by file and forgets a file without any", () => {
    let v = reduce(EMPTY_DEBUG, { type: "debugBreakpoints", file: { path: "C:/a.cpp", breakpoints: [bp(3)] } });
    v = reduce(v, { type: "debugBreakpoints", file: { path: "C:/a.cpp", breakpoints: [bp(3, true)] } });
    expect(breakpointsOf(v, "C:/a.cpp")[0].verified).toBe(true);
    v = reduce(v, { type: "debugBreakpoints", file: { path: "C:/a.cpp", breakpoints: [] } });
    expect(v.breakpoints).toEqual({});
  });

  it("an attached session ends detached and the breakpoints stay", () => {
    let v = fromStatus({ phase: "running", attached: true, files: [{ path: "C:/b.cpp", breakpoints: [bp(9, true)] }], breakpointRoots: [] });
    expect(v.attached).toBe(true);
    v = reduce(v, { type: "debugEnded", exitCode: null, detached: true, error: null, accessDenied: false });
    expect(v.attached).toBe(false);
    expect(breakpointsOf(v, "C:/b.cpp")).toHaveLength(1);
  });

  it("finds a file's breakpoints whatever its case and separators", () => {
    const v = reduce(EMPTY_DEBUG, { type: "debugBreakpoints", file: { path: "C:\\P\\Source\\A.cpp", breakpoints: [bp(3)] } });
    expect(breakpointsOf(v, "c:/p/source/a.cpp")).toHaveLength(1);
    expect(breakpointsOf(v, "C:/P/Source/B.cpp")).toEqual([]);
  });
});

describe("execution control", () => {
  const stop = (reason: string, description: string | null = null) => ({
    stop: 1,
    seq: 1,
    threadId: 1,
    reason,
    description,
    text: null,
    location: null,
    stack: null,
    frames: [],
    totalFrames: 0,
    selected: 0,
  });

  it("a stop that comes after the debuggee went on is dropped", () => {
    let v = reduce(EMPTY_DEBUG, { type: "debugState", phase: "running", attached: false });
    v = reduce(v, { type: "debugStopped", ...stop("step") });
    expect(v.stop).toBeNull();
  });

  it("names the reason of a stop", () => {
    expect(stopReason(stop("breakpoint"))).toEqual({ key: "debug.reason.breakpoint" });
    expect(stopReason(stop("step"))).toEqual({ key: "debug.reason.step" });
    expect(stopReason(stop("pause"))).toEqual({ key: "debug.reason.pause" });
    // Unreal's ensure and check break with a debugger attached.
    expect(stopReason(stop("exception", "Debug break"))).toEqual({ key: "debug.reason.debugBreak" });
    expect(stopReason(stop("exception", "Access violation (0xC0000005)"))).toEqual({
      key: "debug.reason.exception",
      params: { what: "Access violation (0xC0000005)" },
    });
    expect(stopReason(stop("goto"))).toEqual({ key: "debug.reason.other", params: { what: "goto" } });
  });

  describe("what a stop shows", () => {
    it("the first stop of a session opens the Debug panel and leaves a console tab for the Debug console", () => {
      expect(stopShow(stop("breakpoint"), "build", 0, true)).toEqual({ tab: "debug", openPanel: true });
    });

    it("a later step leaves the Debug panel as it is (closed by the user)", () => {
      expect(stopShow(stop("step"), "debug", 0, false)).toEqual({ tab: "debug", openPanel: false });
      expect(stopShow(stop("breakpoint"), "run", 0, false)).toEqual({ tab: "debug", openPanel: false });
    });

    it("never takes the user away from Problems that have problems", () => {
      expect(stopShow(stop("step"), "problems", 3, false)).toEqual({ tab: null, openPanel: false });
      expect(stopShow(stop("breakpoint"), "problems", 3, true)).toEqual({ tab: null, openPanel: true });
      // An empty Problems panel has nothing to read.
      expect(stopShow(stop("step"), "problems", 0, false)).toEqual({ tab: "debug", openPanel: false });
    });

    it("an exception switches and opens anyway", () => {
      expect(stopShow(stop("exception", "Access violation (0xC0000005)"), "problems", 3, false)).toEqual({ tab: "debug", openPanel: true });
      expect(stopShow(stop("exception", "Debug break"), "build", 0, false)).toEqual({ tab: "debug", openPanel: true });
    });

    it("a new session starts fresh: its first stop opens the panel again", () => {
      const first = stopShow(stop("breakpoint"), "debug", 0, true);
      const step = stopShow(stop("step"), "debug", 0, false);
      const nextSession = stopShow(stop("breakpoint"), "debug", 0, true);
      expect([first.openPanel, step.openPanel, nextSession.openPanel]).toEqual([true, false, true]);
    });
  });

  it("tells the session in the status bar", () => {
    expect(sessionLabel("none", null)).toBeNull();
    expect(sessionLabel("running", null)).toEqual({ key: "debug.status.running" });
    expect(sessionLabel("paused", null)).toEqual({ key: "debug.status.paused" });
    expect(sessionLabel("paused", { ...stop("breakpoint"), location: { path: "C:\\P\\Source\\Hero.cpp", line: 42, frame: 2 } })).toEqual({
      key: "debug.status.pausedAt",
      params: { file: "Hero.cpp", line: 42 },
    });
  });
});

describe("call stack", () => {
  let nextId = 1;
  const frame = (fn: string, origin: DebugFrameOrigin, path: string | null = null, line = 0, module: string | null = null): DebugFrame => ({
    id: nextId++,
    function: fn,
    module,
    path,
    pdbPath: null,
    line,
    origin,
  });
  const hero = frame("AHero::Tick", "project", "C:\\P\\Source\\Hero.cpp", 42, "UnrealEditor-Bastion.dll");
  const actor = frame("AActor::TickActor", "engine", "C:\\UE\\Engine\\Source\\Actor.cpp", 1080, "UnrealEditor-Engine.dll");
  const noSymbols = frame("UnrealEditor-Core.dll+0x1a2b3c", "other", null, 0, "UnrealEditor-Core.dll");
  const crt: DebugFrame = { ...frame("abort", "other", null, 12, "ucrtbase.dll"), pdbPath: "D:\\a\\crt\\abort.cpp" };

  /** A paused view whose stop has `frames` of `total`. */
  const paused = (frames: DebugFrame[], total = frames.length, frameShown = 0): DebugView => {
    let v = reduce(EMPTY_DEBUG, { type: "debugState", phase: "paused", attached: false });
    v = reduce(v, {
      type: "debugStopped",
      stop: 5,
      threadId: 1,
      reason: "breakpoint",
      description: null,
      text: null,
      location: frames[frameShown]?.path ? { path: frames[frameShown].path!, line: frames[frameShown].line, frame: frameShown } : null,
      stack: { stop: 5, start: 0, frames, total },
    });
    return v;
  };

  it("formats frames: function, file:line, and the frames that cannot be opened", () => {
    expect(frameFileLine(hero)).toBe("Hero.cpp:42");
    expect(frameFileLine(noSymbols)).toBeNull();
    // Not on this machine: the PDB's file, but no click.
    expect(frameFileLine(crt)).toBe("abort.cpp:12");
    expect([hero, actor, noSymbols, crt].map(canOpenFrame)).toEqual([true, true, false, false]);
  });

  it("copies the stack as one line per frame", () => {
    expect(stackText([hero, noSymbols, crt])).toBe(
      ["AHero::Tick C:\\P\\Source\\Hero.cpp:42", "UnrealEditor-Core.dll+0x1a2b3c", "abort D:\\a\\crt\\abort.cpp:12"].join("\n"),
    );
  });

  it("selects the shown frame at a stop, then the clicked one, and highlights its line", () => {
    let v = paused([noSymbols, actor, hero], 3, 1);
    expect(v.stop?.selected).toBe(1);
    expect(highlightedLocation(v)).toEqual({ path: actor.path, line: 1080 });
    v = selectFrame(v, 2);
    expect(selectedFrame(v)).toBe(hero);
    expect(highlightedLocation(v)).toEqual({ path: hero.path, line: 42 });
    expect(selectFrame(v, 9)).toBe(v);
    // Running again: nothing selected, nothing highlighted.
    v = reduce(v, { type: "debugState", phase: "running", attached: false });
    expect(selectedFrame(v)).toBeNull();
    expect(highlightedLocation(v)).toBeNull();
  });

  it("loads more frames of the same stop only, in order", () => {
    const first = Array.from({ length: 50 }, () => frame("Engine::Fn", "engine", "C:\\UE\\Engine\\A.cpp", 1));
    let v = paused(first, 120);
    expect(hasMoreFrames(v.stop!)).toBe(true);
    const next = Array.from({ length: 50 }, () => frame("Engine::Fn", "engine", "C:\\UE\\Engine\\B.cpp", 2));
    // Another stop's page, or a page that does not follow, is dropped.
    expect(withStackPage(v, { stop: 4, start: 50, frames: next, total: 120 })).toBe(v);
    expect(withStackPage(v, { stop: 5, start: 100, frames: next, total: 120 })).toBe(v);
    v = withStackPage(v, { stop: 5, start: 50, frames: next, total: 120 });
    expect(v.stop?.frames).toHaveLength(100);
    expect(hasMoreFrames(v.stop!)).toBe(true);
    v = withStackPage(v, { stop: 5, start: 100, frames: next.slice(0, 20), total: 120 });
    expect(hasMoreFrames(v.stop!)).toBe(false);
    // Gone on meanwhile.
    const running = reduce(v, { type: "debugState", phase: "running", attached: false });
    expect(withStackPage(running, { stop: 5, start: 120, frames: next, total: 200 })).toBe(running);
  });

  it("folds the engine frames to the project's frames and their boundaries", () => {
    const e = (n: string) => frame(n, "engine", "C:\\UE\\Engine\\X.cpp", 1);
    const p = (n: string) => frame(n, "project", "C:\\P\\Source\\X.cpp", 1);
    // 0 check, 1-2 engine, 3 engine (called by the project), 4-5 project, 6 engine (calls the project), 7-9 engine.
    const frames = [e("check"), e("e1"), e("e2"), e("callee"), p("p1"), p("p2"), e("caller"), e("e7"), e("e8"), e("main")];
    const names = (rows: ReturnType<typeof stackRows>) => rows.map((r) => (r.kind === "frame" ? r.frame.function : `+${r.count}`));
    expect(names(stackRows(frames, true, 0))).toEqual(frames.map((f) => f.function));
    expect(names(stackRows(frames, false, 0))).toEqual(["check", "+2", "callee", "p1", "p2", "caller", "+3"]);
    // The selected frame stays.
    expect(names(stackRows(frames, false, 8))).toEqual(["check", "+2", "callee", "p1", "p2", "caller", "+1", "e8", "+1"]);
    expect(stackRows(frames, false, 0).find((r) => r.kind === "frame" && r.frame.function === "p1")).toMatchObject({ index: 4 });
    // No project frame: nothing to fold to.
    const engineOnly = [e("a"), noSymbols, e("b")];
    expect(names(stackRows(engineOnly, false, 0))).toEqual(["a", noSymbols.function, "b"]);
  });
});

describe("breakpoint gutter", () => {
  const roots = ["C:\\Projects\\Game", "C:/UE_5.4/Engine"];

  it("only C++ files of the project and the engine take breakpoints", () => {
    expect(canHaveBreakpoints("C:\\Projects\\Game\\Source\\Hero.cpp", roots)).toBe(true);
    expect(canHaveBreakpoints("c:/projects/game/Source/Hero.H", roots)).toBe(true);
    expect(canHaveBreakpoints("C:\\UE_5.4\\Engine\\Source\\Core.inl", roots)).toBe(true);
    expect(canHaveBreakpoints("C:\\UE_5.4\\Engine\\Source\\X.hpp", roots)).toBe(true);
    expect(canHaveBreakpoints("C:\\Projects\\Game\\Source\\Tool.cs", roots)).toBe(false);
    expect(canHaveBreakpoints("C:\\Projects\\Game\\Config\\Default.ini", roots)).toBe(false);
    expect(canHaveBreakpoints("C:\\Projects\\GameTwo\\A.cpp", roots)).toBe(false);
    expect(canHaveBreakpoints("C:\\UE_5.4\\Samples\\A.cpp", roots)).toBe(false);
    expect(canHaveBreakpoints("C:\\Projects\\Game\\Source\\Hero.cpp", [])).toBe(false);
  });

  it("dots are filled when bound, hollow with the reason otherwise", () => {
    const unbound = [bp(10), { line: 20, verified: false, boundLine: null, message: "No code at this line" }];
    expect(gutterMarks(unbound, "none")).toEqual([
      { line: 10, bound: false, tip: { kind: "noSession" } },
      { line: 20, bound: false, tip: { kind: "noSession" } },
    ]);
    expect(gutterMarks(unbound, "running")).toEqual([
      { line: 10, bound: false, tip: { kind: "pending" } },
      { line: 20, bound: false, tip: { kind: "message", message: "No code at this line" } },
    ]);
    expect(gutterMarks([bp(10, true)], "running")).toEqual([{ line: 10, bound: true, tip: { kind: "bound" } }]);
  });

  it("a breakpoint moved by the host shows on its bound line", () => {
    const moved = { line: 12, verified: true, boundLine: 14, message: null };
    expect(gutterMarks([moved], "paused")).toEqual([{ line: 14, bound: true, tip: { kind: "moved", set: 12 } }]);
    // Two set lines bound on the same line: one dot.
    expect(gutterMarks([moved, bp(14, true)], "paused")).toHaveLength(1);
  });

  it("toggling adds a line, or removes what is set or shown there", () => {
    expect(toggledLines([], 5)).toEqual([5]);
    expect(toggledLines([bp(9), bp(3)], 5)).toEqual([3, 5, 9]);
    expect(toggledLines([bp(3), bp(5)], 5)).toEqual([3]);
    const moved = { line: 12, verified: true, boundLine: 14, message: null };
    expect(toggledLines([moved, bp(3)], 14)).toEqual([3]);
    expect(toggledLines([moved], 12)).toEqual([]);
  });
});

describe("debug launch", () => {
  const ue = ["DebugGame", "Development", "Shipping"];

  it("suggests DebugGame for Development only", () => {
    expect(betterDebugConfiguration("Development", ue)).toBe("DebugGame");
    expect(betterDebugConfiguration("DebugGame", ue)).toBeNull();
    expect(betterDebugConfiguration("Shipping", ue)).toBeNull();
    expect(betterDebugConfiguration("Debug", ["Debug", ...ue, "Test"])).toBeNull();
    // No DebugGame to switch to: no hint.
    expect(betterDebugConfiguration("Development", ["Development"])).toBeNull();
  });

  it("tells how to get the engine symbols by engine kind", () => {
    expect(symbolsNoticeKeys("launcher").message).toBe("debug.symbols.launcher");
    expect(symbolsNoticeKeys("source").message).toBe("debug.symbols.build");
    expect(symbolsNoticeKeys("customInstalled").message).toBe("debug.symbols.build");
  });

  it("leaves the view alone on the symbols notice", () => {
    const v = reduce(EMPTY_DEBUG, { type: "debugSymbolsMissing", engine: "C:/UE@5.5.4", kind: "launcher" });
    expect(v).toBe(EMPTY_DEBUG);
  });

  it("a denied attach says to run Fennec as administrator", () => {
    const ended = { type: "debugEnded" as const, exitCode: null, detached: true };
    expect(endedError({ ...ended, error: null, accessDenied: false })).toBeNull();
    expect(endedError({ ...ended, error: "access denied: run Fennec as administrator…", accessDenied: true })).toEqual({ key: "debug.attachDenied" });
    expect(endedError({ ...ended, error: "the debug host stopped", accessDenied: false })).toEqual({ text: "the debug host stopped" });
  });
});

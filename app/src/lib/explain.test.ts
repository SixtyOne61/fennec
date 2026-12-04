import { describe, expect, it } from "vitest";
import { IDLE, apply, begin, failed, isBusy, isLoadingModel, stopping, targetTitle } from "./explain";
import type { ExplainEvent } from "./ipc";

const symbol = { kind: "symbol", file: "Source/Foo.cpp", line: 42 } as const;
const tok = (id: number, text: string): ExplainEvent => ({ event: "token", id, text });

describe("explanation states", () => {
  it("names the target before the backend does", () => {
    expect(targetTitle(symbol)).toBe("Source/Foo.cpp:42");
    expect(targetTitle({ kind: "file", file: "A/B.h" })).toBe("A/B.h");
    expect(targetTitle({ kind: "error", message: "  LogX: Error: boom\nstack" })).toBe("LogX: Error: boom");
    expect(targetTitle({ kind: "error", message: "x".repeat(300) })).toHaveLength(100);
  });

  it("goes starting, generating, done and keeps the text", () => {
    let s = begin(1, symbol);
    expect(s).toMatchObject({ status: "starting", title: "Source/Foo.cpp:42", text: "" });
    expect(isBusy(s)).toBe(true);
    s = apply(s, { event: "started", id: 1, kind: "symbol", title: "AFoo::Bar", truncated: true });
    expect(s).toMatchObject({ status: "starting", title: "AFoo::Bar", truncated: true });
    s = apply(apply(s, tok(1, "Il ")), tok(1, "fait"));
    expect(s).toMatchObject({ status: "generating", text: "Il fait" });
    expect(isBusy(s)).toBe(true);
    s = apply(s, { event: "done", id: 1 });
    expect(s).toMatchObject({ status: "done", text: "Il fait" });
    expect(isBusy(s)).toBe(false);
  });

  it("is loading the model only while starting and the LLM process loads", () => {
    const s = begin(1, symbol);
    expect(isLoadingModel(s, "loading")).toBe(true);
    expect(isLoadingModel(s, "ready")).toBe(false);
    expect(isLoadingModel(apply(s, tok(1, "a")), "loading")).toBe(false);
  });

  it("ignores the events of an older request", () => {
    const s = apply(begin(2, symbol), tok(1, "old"));
    expect(s.text).toBe("");
    expect(apply(s, { event: "done", id: 1 }).status).toBe("starting");
    expect(apply(s, { event: "error", id: 1, code: "failed", message: "x" }).status).toBe("starting");
  });

  it("stops at once and drops the tokens still on their way", () => {
    let s = apply(begin(1, symbol), tok(1, "abc"));
    s = stopping(s);
    expect(s).toMatchObject({ status: "stopped", text: "abc" });
    expect(isBusy(s)).toBe(false);
    s = apply(s, tok(1, "def"));
    expect(s.text).toBe("abc");
    // The backend's confirmation, and a late "done", change nothing.
    expect(apply(s, { event: "cancelled", id: 1 }).status).toBe("stopped");
    expect(apply(s, { event: "done", id: 1 }).status).toBe("stopped");
  });

  it("stopping an idle, finished or failed answer does nothing", () => {
    expect(stopping(IDLE)).toBe(IDLE);
    const done = apply(apply(begin(1, symbol), tok(1, "a")), { event: "done", id: 1 });
    expect(stopping(done)).toBe(done);
  });

  it("a cancel from the backend alone (server unloaded) also stops", () => {
    const s = apply(apply(begin(1, symbol), tok(1, "a")), { event: "cancelled", id: 1 });
    expect(s).toMatchObject({ status: "stopped", text: "a" });
  });

  it("keeps the reason of an error, and what came before it", () => {
    let s = apply(begin(1, symbol), tok(1, "début"));
    s = apply(s, { event: "error", id: 1, code: "failed", message: "HTTP 500" });
    expect(s).toMatchObject({ status: "error", text: "début", error: { code: "failed", message: "HTTP 500" } });
    expect(apply(s, tok(1, "x")).text).toBe("début");
    expect(apply(s, { event: "done", id: 1 }).status).toBe("error");
    expect(apply(s, { event: "cancelled", id: 1 }).status).toBe("error");
  });

  it("an error before anything starts carries its code", () => {
    const s = apply(begin(1, symbol), { event: "error", id: 1, code: "explanationsOff", message: "off" });
    expect(s.error?.code).toBe("explanationsOff");
  });

  it("a request that cannot be sent is an error", () => {
    expect(failed(begin(1, symbol), "no backend")).toMatchObject({ status: "error", error: { code: "failed", message: "no backend" } });
  });

  it("a new request replaces the answer", () => {
    const old = apply(begin(1, symbol), tok(1, "ancienne"));
    const s = begin(2, { kind: "file", file: "A.h" });
    expect(s).toMatchObject({ id: 2, status: "starting", text: "", title: "A.h" });
    expect(apply(s, tok(1, "tard")).text).toBe("");
    expect(old.text).toBe("ancienne");
  });
});

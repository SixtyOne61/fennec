import { describe, expect, it } from "vitest";
import {
  IDLE,
  answerMarkdown,
  apply,
  begin,
  citationPath,
  explanationsReady,
  failed,
  isBusy,
  isLoadingModel,
  offer,
  offerLabel,
  stopping,
  targetTitle,
  waitingModel,
} from "./explain";
import type { AiInstallStatus, ExplainEvent } from "./ipc";

const symbol = { kind: "symbol", file: "Source/Foo.cpp", line: 42 } as const;
const tok = (id: number, text: string): ExplainEvent => ({ event: "token", id, text });

describe("explanation states", () => {
  it("names the target before the backend does", () => {
    expect(targetTitle(symbol)).toBe("Source/Foo.cpp:42");
    expect(targetTitle({ kind: "file", file: "A/B.h" })).toBe("A/B.h");
    expect(targetTitle({ kind: "error", message: "  LogX: Error: boom\nstack" })).toBe("LogX: Error: boom");
    expect(targetTitle({ kind: "error", message: "x".repeat(300) })).toHaveLength(100);
    expect(targetTitle({ kind: "selection", file: "A/B.cpp", startLine: 3, endLine: 9 })).toBe("A/B.cpp:3-9");
    expect(targetTitle({ kind: "selection", file: "A/B.cpp", startLine: 3, endLine: 3 })).toBe("A/B.cpp:3");
    expect(targetTitle({ kind: "question", text: "  Where are NPCs spawned?\nand why" })).toBe("Where are NPCs spawned?");
    expect(targetTitle({ kind: "question", text: "q".repeat(300) })).toHaveLength(100);
  });

  it("keeps the engine root the backend gives, for the cited engine paths", () => {
    const s = apply(begin(2, symbol), { event: "started", id: 2, kind: "selection", title: "A.h:1-2", truncated: false, engineRoot: String.raw`D:\UE_5.4` });
    expect(s).toMatchObject({ kind: "selection", engineRoot: String.raw`D:\UE_5.4` });
    expect(begin(3, symbol).engineRoot).toBeNull();
  });

  it("opens a cited engine path in the engine, anything else in the project", () => {
    const header = "Engine/Source/Runtime/Engine/Classes/GameFramework/Actor.h";
    const win = String.raw`Engine\Source\Runtime\Engine\Classes\GameFramework\Actor.h`;
    expect(citationPath(header, String.raw`C:\Game`, String.raw`D:\UE_5.4`)).toBe(`D:\\UE_5.4\\${win}`);
    expect(citationPath(header, String.raw`C:\Game`, null)).toBe(`C:\\Game\\${win}`);
    expect(citationPath("Source/A.cpp", String.raw`C:\Game`, String.raw`D:\UE_5.4`)).toBe(String.raw`C:\Game\Source\A.cpp`);
    expect(citationPath("Source/A.cpp", null, null)).toBeNull();
  });

  it("copies the answer as Markdown under what it explains", () => {
    const s = { ...begin(1, symbol), title: "AFoo::Bar", text: "It **spawns**.\n\n- a\n" };
    expect(answerMarkdown(s)).toBe("**AFoo::Bar**\n\nIt **spawns**.\n\n- a\n");
  });

  it("goes starting, generating, done and keeps the text", () => {
    let s = begin(1, symbol);
    expect(s).toMatchObject({ status: "starting", title: "Source/Foo.cpp:42", text: "" });
    expect(isBusy(s)).toBe(true);
    s = apply(s, { event: "started", id: 1, kind: "symbol", title: "AFoo::Bar", truncated: true, engineRoot: null });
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
    const s = apply(begin(1, symbol), { event: "error", id: 1, code: "notInstalled", message: "not downloaded" });
    expect(s.error?.code).toBe("notInstalled");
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

describe("download prompt (option off)", () => {
  const t = (key: string, vars: Record<string, string | number> = {}) => key + (vars.size ? ` ${vars.size}` : vars.n ? ` ${vars.n}` : "");
  const install = (wanted: boolean, ready: boolean, toDownload: number): AiInstallStatus => ({
    features: [
      { feature: "semantic_search", wanted: true, ready: true, frees: 0, toDownload: 0 },
      { feature: "explanations", wanted, ready, frees: 0, toDownload },
    ],
    progress: null,
    error: null,
    pendingDeletes: 0,
  });

  it("asks nothing of the backend and keeps the target", () => {
    const s = offer(3, symbol);
    expect(s).toMatchObject({ id: 3, status: "off", kind: "symbol", title: "Source/Foo.cpp:42", target: symbol });
    expect(isBusy(s)).toBe(false);
  });

  it("turns an explanationsOff reply into the offer", () => {
    const s = apply(begin(1, symbol), { event: "error", id: 1, code: "explanationsOff", message: "explanations are off" });
    expect(s).toMatchObject({ status: "off", error: null, target: symbol });
  });

  it("waits for the model once the option is checked", () => {
    expect(waitingModel(offer(1, symbol)).status).toBe("waitingModel");
    // Only from the offer.
    expect(waitingModel(begin(1, symbol)).status).toBe("starting");
  });

  it("says what the button downloads, or only turns the option on with a custom endpoint", () => {
    expect(offerLabel("", install(false, false, 2_500_000_000), t, "en")).toBe("explain.download size.gb 2.5");
    expect(offerLabel("http://localhost:11434", install(false, false, 2_500_000_000), t, "en")).toBe("explain.enable");
    // Nothing left to download (files already there).
    expect(offerLabel("", install(false, false, 0), t)).toBe("explain.enable");
    expect(offerLabel("", null, t)).toBe("explain.enable");
  });

  it("is ready when the option is wanted and its model there", () => {
    expect(explanationsReady(install(true, true, 0))).toBe(true);
    expect(explanationsReady(install(true, false, 10))).toBe(false);
    expect(explanationsReady(install(false, true, 0))).toBe(false);
    expect(explanationsReady(null)).toBe(false);
  });
});

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { showError, toast } = vi.hoisted(() => ({ showError: vi.fn(), toast: vi.fn() }));
vi.mock("./state.svelte", () => ({ showError, toast }));

import { copyText, tipPoint } from "./clipboard";

const writeText = vi.fn<(text: string) => Promise<void>>();

beforeEach(() => {
  writeText.mockReset();
  showError.mockReset();
  toast.mockReset();
  vi.stubGlobal("navigator", { clipboard: { writeText } });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("copyText", () => {
  it("writes the text and shows no toast on success", async () => {
    writeText.mockResolvedValue();
    expect(await copyText("hello", { anchor: { x: 10, y: 20 } })).toBe(true);
    expect(writeText).toHaveBeenCalledWith("hello");
    expect(showError).not.toHaveBeenCalled();
    expect(toast).not.toHaveBeenCalled();
  });

  it("writes what a lazy text resolves to", async () => {
    writeText.mockResolvedValue();
    expect(await copyText(async () => "built")).toBe(true);
    expect(writeText).toHaveBeenCalledWith("built");
  });

  it("shows one error toast when the clipboard refuses", async () => {
    const err = new Error("denied");
    writeText.mockRejectedValue(err);
    expect(await copyText("hello")).toBe(false);
    expect(showError).toHaveBeenCalledTimes(1);
    expect(showError).toHaveBeenCalledWith(err);
    expect(toast).not.toHaveBeenCalled();
  });

  it("shows one error toast with the given title when the text cannot be built", async () => {
    expect(await copyText(() => Promise.reject("no index"), { errorTitle: "Context failed" })).toBe(false);
    expect(writeText).not.toHaveBeenCalled();
    expect(toast).toHaveBeenCalledTimes(1);
    expect(toast).toHaveBeenCalledWith({ severity: "error", title: "Context failed", message: "no index" });
    expect(showError).not.toHaveBeenCalled();
  });
});

describe("tipPoint", () => {
  it("keeps a point", () => {
    expect(tipPoint({ x: 3, y: 4 })).toEqual({ x: 3, y: 4 });
  });

  it("centers above an element", () => {
    const el = { getBoundingClientRect: () => ({ left: 100, top: 50, width: 40, height: 20 }) } as unknown as Element;
    expect(tipPoint(el)).toEqual({ x: 120, y: 50 });
  });
});

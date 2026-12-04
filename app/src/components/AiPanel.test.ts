// Server-side render of the panel in its "option off" states: the download
// prompt of the first "Explain".
import { afterEach, describe, expect, it } from "vitest";
import { render } from "svelte/server";
import { offer, waitingModel, IDLE } from "../lib/explain";
import { explanation } from "../lib/explain.svelte";
import type { AiInstallStatus, ModuleView } from "../lib/ipc";
import { app } from "../lib/state.svelte";
import AiPanel from "./AiPanel.svelte";

const target = { kind: "symbol", file: "Source/Foo.cpp", line: 42 } as const;

function aiModule(values: Record<string, unknown>): ModuleView {
  return {
    manifest: { id: "ai", name: "AI", description: "", default_enabled: false, dependencies: [] },
    enabled: true,
    schema: [],
    values: { explanations: false, custom_endpoint: "", ...values },
  };
}

const install = (toDownload: number): AiInstallStatus => ({
  features: [{ feature: "explanations", wanted: false, ready: false, frees: 0, toDownload }],
  progress: null,
  error: null,
  pendingDeletes: 0,
});

/** The text a reader sees and the number of buttons. */
function shown() {
  const body = render(AiPanel).body.replace(/<!--.*?-->/g, "");
  return { text: body.replace(/<[^>]*>/g, " ").replace(/\s+/g, " "), buttons: (body.match(/<button/g) ?? []).length };
}

afterEach(() => {
  explanation.s = IDLE;
  app.modules = [];
  app.aiInstall = null;
});

describe("AiPanel download prompt", () => {
  it("offers one button with the model's size", () => {
    app.modules = [aiModule({})];
    app.aiInstall = install(2_500_000_000);
    explanation.s = offer(1, target);
    const { text, buttons } = shown();
    expect(text).toMatch(/Download the explanation model \(2[.,]5 GB\)/);
    expect(text).toContain("Source/Foo.cpp:42");
    // The download button and the panel's close button.
    expect(buttons).toBe(2);
    expect(text).not.toContain("Turn on explanations");
  });

  it("has nothing to download with a custom endpoint", () => {
    app.modules = [aiModule({ custom_endpoint: "http://localhost:11434" })];
    app.aiInstall = install(2_500_000_000);
    explanation.s = offer(1, target);
    const { text } = shown();
    expect(text).toContain("Turn on explanations");
    expect(text).not.toContain("Download");
  });

  it("then waits for the model, with the download's progress", () => {
    app.modules = [aiModule({ explanations: true })];
    app.aiInstall = { ...install(2_500_000_000), progress: { asset: "llm", done: 1, total: 4, step: "download" } };
    explanation.s = waitingModel(offer(1, target));
    const { text } = shown();
    expect(text).not.toContain("Download the explanation model");
    expect(text).toContain("25");
    expect(text).toContain("The explanation starts as soon as the model is ready.");
  });
});

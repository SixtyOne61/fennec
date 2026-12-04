// "Ask the external agent" and "Copy context" from the viewer's menu, a
// Problems row or a console error line. Fennec writes the context, opens the
// agent in a new terminal and stops there: nothing comes back from it.
import { agentConfigured } from "./agent";
import { t } from "./i18n.svelte";
import { api, type ErrorLocation, type ExplainTarget } from "./ipc";
import { app, toast } from "./state.svelte";

/** Whether a context can be built: a project with its index (the context comes from it). */
export function contextAvailable(): boolean {
  return app.index != null;
}

/** Whether "Ask the external agent" shows: an agent configured in Settings, and a context to give it. */
export function agentAvailable(): boolean {
  return contextAvailable() && agentConfigured(app.settings?.general.external_agent);
}

/** "Copy context": the Markdown the agent would get, on the clipboard. */
export async function copyContext(target: ExplainTarget): Promise<void> {
  try {
    await navigator.clipboard.writeText(await api.agent.context(target));
    toast({ severity: "info", title: t("agent.copied"), message: "" });
  } catch (e) {
    toast({ severity: "error", title: t("agent.copyFailed"), message: String(e) });
  }
}

/** "Ask the external agent": the context goes to a file, the agent opens on it in a new terminal. */
export async function askAgent(target: ExplainTarget, location: ErrorLocation | null = null): Promise<void> {
  try {
    const r = await api.agent.handoff(target, location);
    toast({
      severity: "info",
      title: t("agent.opened", { agent: r.agent }),
      message: t(r.windowsTerminal ? "agent.openedTerminal" : "agent.openedConsole"),
    });
  } catch (e) {
    toast({ severity: "error", title: t("agent.failed"), message: String(e) });
  }
}

// "Ask the external agent" and "Copy context": when they show and what they
// send. Pure, so it is tested without the app. Fennec hands the context off
// and stops: it never reads what the agent answers.
import type { AgentPreset, ErrorLocation, ExplainTarget, Problem, Settings } from "./ipc";

type ExternalAgent = Settings["general"]["external_agent"];

/** Command templates of the presets, as the backend has them (shown in Settings). */
export const AGENT_TEMPLATES: Record<Exclude<AgentPreset, "none" | "custom">, string> = {
  claude: 'claude "Read {contextFile} and help me with it."',
  codex: 'codex "Read {contextFile} and help me with it."',
};

/** Preset names in Settings (product names, not translated). */
export const AGENT_LABELS: Record<Exclude<AgentPreset, "none">, string> = {
  claude: "Claude Code",
  codex: "Codex CLI",
  custom: "Custom",
};

/** Whether an agent is configured: a preset, or a custom command that is not blank. */
export function agentConfigured(agent: ExternalAgent | null | undefined): boolean {
  if (!agent || agent.preset === "none") return false;
  return agent.preset !== "custom" || agent.command.trim() !== "";
}

/** The template the agent runs with (`null` with no agent). */
export function agentTemplate(agent: ExternalAgent | null | undefined): string | null {
  if (!agent || agent.preset === "none") return null;
  return agent.preset === "custom" ? agent.command : AGENT_TEMPLATES[agent.preset];
}

/** Where a problem is, for `{file}` and `{line}`; `null` without a location. */
export function problemLocation(p: Problem | null | undefined): ErrorLocation | null {
  const loc = p?.diagnostic.location;
  return loc ? { file: loc.file, line: loc.line } : null;
}

/**
 * What the viewer's menu hands off among its targets (see `viewerTargets`):
 * the selection, else the symbol. A file alone is not offered.
 */
export function agentViewerTarget(targets: ExplainTarget[]): ExplainTarget | undefined {
  return targets.find((t) => t.kind === "selection") ?? targets.find((t) => t.kind === "symbol");
}

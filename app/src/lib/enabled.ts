// Whether the build / run / debug / Unreal actions are possible now, and why
// not. Pure: `commands()` (`actions.svelte.ts`) feeds it the app state and is
// the only caller; the toolbar, the menus, the shortcuts and the palette all
// read the answer through `commands()` (`isEnabled`, `disabledReason`).
//
// A rule returns `null` when the action is possible, else a translation key
// under `reason.*` that says why not (shown in the disabled control's tooltip).

/** Phase of a debug session, as `DebugPhase`. */
export type SessionPhase = "none" | "starting" | "running" | "paused" | "ending";

/** The part of the app state the rules read. */
export interface ActionState {
  hasProject: boolean;
  unreal: boolean;
  /** The project has something to run (Play). */
  hasRunModes: boolean;
  /** A build of Fennec's runs (Build, Rebuild, Clean, project files). */
  building: boolean;
  /** A Play / Run that Fennec started runs. */
  running: boolean;
  /** A Play is being handled (`app.launching`). */
  launching: boolean;
  /** The project's Unreal editor runs (Fennec's or not). */
  editorRunning: boolean;
  /** A Live Coding compile is under way. */
  liveCoding: boolean;
  /** The `debug` module is on. */
  debugModule: boolean;
  debugPhase: SessionPhase;
}

/** A translation key under `reason.*`, or `null`: the action is possible. */
export type Reason = string | null;

export type Rule = (s: ActionState) => Reason;

/** The first reason that applies, in order. */
function first(...checks: [boolean, string][]): Reason {
  return checks.find(([applies]) => applies)?.[1] ?? null;
}

const buildRule: Rule = (s) =>
  first(
    [!s.hasProject, "reason.noProject"],
    [s.launching, "reason.launching"],
    [s.building, "reason.buildRunning"],
  );

/**
 * Play while the Unreal editor runs brings it to the front (the backend's
 * behaviour): allowed. A .NET Run that runs blocks a second one.
 */
const playRule: Rule = (s) =>
  first(
    [!s.hasProject, "reason.noProject"],
    [!s.hasRunModes, "reason.noRunMode"],
    [s.launching, "reason.launching"],
    [s.building, "reason.buildRunning"],
    [!s.unreal && s.running, "reason.runRunning"],
  );

const debugModuleRule: Rule = (s) =>
  first(
    [!s.unreal, "reason.unrealOnly"],
    [!s.debugModule, "reason.debugModuleOff"],
  );

const debugRule: Rule = (s) =>
  debugModuleRule(s) ??
  first(
    [s.launching, "reason.launching"],
    [s.building, "reason.buildRunning"],
    [s.running, "reason.runRunning"],
    [s.debugPhase !== "none", "reason.debugActive"],
  );

const attachRule: Rule = (s) =>
  debugModuleRule(s) ??
  first(
    [s.launching, "reason.launching"],
    [s.debugPhase !== "none", "reason.debugActive"],
  );

/** Stop applies to what Fennec started; an ending session is already stopping. */
const stopRule: Rule = (s) =>
  first(
    [!s.building && !s.running && s.debugPhase === "none", "reason.nothingRunning"],
    [!s.building && !s.running && s.debugPhase === "ending", "reason.debugEnding"],
  );

const whilePaused: Rule = (s) => (s.debugPhase === "paused" ? null : "reason.debugNotPaused");

const unrealRule: Rule = (s) => (s.unreal ? null : "reason.unrealOnly");

const unrealBuildRule: Rule = (s) => unrealRule(s) ?? (s.building ? "reason.buildRunning" : null);

export const RULES: Record<string, Rule> = {
  build: buildRule,
  rebuild: buildRule,
  clean: buildRule,
  play: playRule,
  run_without_build: playRule,
  stop: stopRule,
  debug: debugRule,
  debug_attach: attachRule,
  debug_continue: whilePaused,
  debug_pause: (s) => (s.debugPhase === "running" ? null : "reason.debugNotRunning"),
  debug_step_over: whilePaused,
  debug_step_into: whilePaused,
  debug_step_out: whilePaused,
  // Without an editor its shortcut says so (a toast): kept enabled.
  unreal_live_coding: (s) => unrealRule(s) ?? (s.liveCoding ? "reason.liveCodingCompiling" : null),
  unreal_focus_editor: (s) => unrealRule(s) ?? (s.editorRunning ? null : "reason.editorNotRunning"),
  unreal_regenerate: unrealBuildRule,
  unreal_deep_clean: unrealBuildRule,
};

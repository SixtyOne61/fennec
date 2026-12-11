// What closing the project stops, as the backend does it (`close_project`
// → `Session::shutdown`): `build_close` kills the build and forgets the run
// (a running game or editor is left alone), `debug_close` ends the debug
// session (a launched debuggee is terminated, an attached one detached).

import type { SessionPhase } from "./enabled";

/** The part of the app state that says what runs. */
export interface CloseState {
  /** A build of Fennec's runs. */
  building: boolean;
  /** A Play / Run that Fennec started runs. */
  running: boolean;
  /** A Play is being handled (`app.launching`). */
  launching: boolean;
  debugPhase: SessionPhase;
  /** The debug session is attached to a process Fennec did not launch. */
  debugAttached: boolean;
}

/**
 * One consequence of closing the project, in the order shown:
 * - `build`: the build is stopped;
 * - `launch`: the Play being launched is abandoned;
 * - `debugLaunched`: the debug session ends, the editor launched under the debugger closes;
 * - `debugAttached`: the debugger detaches, the process keeps running;
 * - `runKept`: the game / editor started by Fennec keeps running, no longer followed.
 */
export type CloseEffect = "build" | "launch" | "debugLaunched" | "debugAttached" | "runKept";

/** What closing the project now would stop; empty: nothing runs, close at once. */
export function closeEffects(s: CloseState): CloseEffect[] {
  const out: CloseEffect[] = [];
  if (s.building) out.push("build");
  if (s.launching) out.push("launch");
  if (s.debugPhase !== "none") out.push(s.debugAttached ? "debugAttached" : "debugLaunched");
  if (s.running) out.push("runKept");
  return out;
}

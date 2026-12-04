// Actions of the `ai` module that the always-loaded UI (status bar, option
// status) can trigger. Kept out of `ai.svelte.ts` so that file is only ever
// imported with import(), once the module is on (ADR-0002).

import { api } from "./ipc";
import { showError } from "./state.svelte";

export async function downloadAi(): Promise<void> {
  try {
    await api.ai.download();
  } catch (e) {
    showError(e);
  }
}

/** Unloads the model now instead of waiting for the idle delay. */
export async function stopAiServers(): Promise<void> {
  try {
    await api.ai.stopServers();
  } catch (e) {
    showError(e);
  }
}

export async function cancelAiDownload(): Promise<void> {
  try {
    await api.ai.cancelDownload();
  } catch (e) {
    showError(e);
  }
}

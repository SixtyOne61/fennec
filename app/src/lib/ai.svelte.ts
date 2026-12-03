// The `ai` module in the frontend: loaded with import() only once the module
// is on. Follows the install state broadcast by the backend.

import { listen } from "@tauri-apps/api/event";
import { api, type AiInstallStatus, type AiRuntimeState } from "./ipc";
import { app, showError } from "./state.svelte";

let started = false;

/** Starts following the install state (idempotent). */
export async function startAi(): Promise<void> {
  if (started) return;
  started = true;
  try {
    await listen<AiInstallStatus>("ai-install", (e) => (app.aiInstall = e.payload));
    await listen<AiRuntimeState>("ai-runtime", (e) => (app.aiRuntime = e.payload));
    app.aiInstall = await api.ai.installStatus();
  } catch (e) {
    started = false;
    showError(e);
  }
}

export async function downloadAi(): Promise<void> {
  try {
    await api.ai.download();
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

// "Check for updates", on demand only: no network request until the user asks.
// The installer is signed and verified by the updater plugin. On Windows the
// NSIS installer (passive mode) closes Fennec, installs, then relaunches it.
import { ask, message } from "@tauri-apps/plugin-dialog";
import { t } from "./i18n.svelte";
import { app } from "./state.svelte";

export const update = $state({
  state: "idle" as "idle" | "checking" | "downloading",
  /** Download progress, `null` while the size is unknown. */
  percent: null as number | null,
  /** The version a check found and the user left for later: the status bar offers it. */
  available: null as string | null,
});

export function updateLabel(): string {
  if (update.state === "checking") return t("update.checking");
  if (update.state === "downloading") {
    return update.percent != null ? t("update.downloadingPercent", { percent: update.percent }) : t("update.downloading");
  }
  if (update.available) return t("update.availableShort", { version: update.available });
  return t("update.check");
}

/** The status bar shows the update item only while it has something to say. */
export function updateShown(): boolean {
  return update.state !== "idle" || update.available != null;
}

export async function checkForUpdates() {
  if (update.state !== "idle") return;
  update.state = "checking";
  try {
    const { check } = await import("@tauri-apps/plugin-updater");
    const found = await check();
    if (!found) {
      update.available = null;
      await message(t("update.upToDate", { version: app.version }), { title: t("update.title") });
      return;
    }
    update.available = found.version;
    const notes = found.body?.trim() ? `\n\n${found.body.trim()}` : "";
    const ok = await ask(t("update.available", { version: found.version, current: found.currentVersion, notes }), {
      title: t("update.availableTitle"),
      okLabel: t("update.install"),
      cancelLabel: t("update.later"),
    });
    if (!ok) return;
    let total = 0;
    let received = 0;
    update.state = "downloading";
    update.percent = null;
    await found.downloadAndInstall((e) => {
      if (e.event === "Started") total = e.data.contentLength ?? 0;
      else if (e.event === "Progress") {
        received += e.data.chunkLength;
        update.percent = total ? Math.round((received / total) * 100) : null;
      }
    });
  } catch (e) {
    await message(t("update.failed", { message: String(e) }), { title: t("update.title"), kind: "error" });
  } finally {
    update.state = "idle";
    update.percent = null;
  }
}

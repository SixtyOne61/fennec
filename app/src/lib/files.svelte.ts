// The Files view's tree, wired to the backend: lists folders on expand,
// re-lists them on watcher events, opens files, reveals the active file.
// Loaded with the sidebar (or the "Reveal active file" command), not at startup.
import { FileTree, isBinaryName, relativeTo, toAbsolute, type TreeRow } from "./fileTree";
import { t } from "./i18n.svelte";
import { api } from "./ipc";
import { app, currentProjectGeneration, navigate, onFilesChanged, projectRoot, showError, toast } from "./state.svelte";

const tree = new FileTree();

/** Reactive face of the tree: components read `rows` and `selected`. */
export const files = $state({
  rows: [] as TreeRow[],
  /** Selected row (relative path). */
  selected: null as string | null,
  /** The tree must scroll to `selected` (set by "Reveal active file"). */
  pendingReveal: false,
});

let generation = -1;
/** Latest listing request per folder: an older answer arriving late is dropped. */
const requests = new Map<string, number>();
let requestSeq = 0;

function refresh() {
  files.rows = tree.rows();
  const expanded = tree.expandedList();
  if (expanded.join("\n") !== app.layout.expandedFolders.join("\n")) app.layout.expandedFolders = expanded;
}

/** A new project or folder: start over from its saved expanded folders. */
function sync(): boolean {
  if (generation === currentProjectGeneration()) return false;
  generation = currentProjectGeneration();
  tree.restore(app.layout.expandedFolders);
  requests.clear();
  files.rows = [];
  files.selected = null;
  return true;
}

async function list(dir: string): Promise<void> {
  const gen = generation;
  const seq = ++requestSeq;
  requests.set(dir, seq);
  try {
    const entries = await api.listFolder(dir);
    if (gen !== generation || requests.get(dir) !== seq) return;
    tree.setListing(dir, entries);
  } catch {
    // Gone or unreadable: dropped silently (spec, "Sidebar").
    if (gen !== generation || requests.get(dir) !== seq) return;
    tree.listingFailed(dir);
  }
  requests.delete(dir);
  refresh();
}

/** Lists the root and every expanded folder again (first show, rescan). */
async function listAll() {
  await Promise.all(tree.foldersToList().map(list));
}

/** Called when the Files view is shown: lists what is not listed yet. */
export function ensureTree() {
  if (sync() || !tree.isListed("")) void listAll();
}

/**
 * Lists everything shown again. Expanded excluded folders (e.g. Saved/Logs)
 * need it: the watcher drops events inside excluded folders.
 */
export function refreshTree() {
  sync();
  void listAll();
}

export function toggleFolder(path: string) {
  ensureTree();
  if (tree.isExpanded(path)) {
    tree.collapse(path);
    refresh();
  } else {
    const load = tree.expand(path);
    refresh();
    if (load) void list(path);
  }
}

export function absolutePath(rel: string): string {
  return toAbsolute(projectRoot() ?? "", rel);
}

/** Click on a file: the viewer for text, a notice for binary files. */
export function openFile(row: TreeRow) {
  files.selected = row.path;
  const path = absolutePath(row.path);
  if (isBinaryName(row.name)) {
    toast({
      severity: "info",
      title: t("files.binary"),
      message: row.name,
      action: { label: t("files.revealInExplorer"), run: () => revealInExplorer(path) },
    });
    return;
  }
  navigate(path);
}

export function revealInExplorer(path: string) {
  api.revealInExplorer(path).catch(showError);
}

/**
 * "Reveal active file": shows the Files view, expands the parents of the
 * active tab's file and scrolls to it. Names are matched ignoring case, as
 * paths from compilers and logs may differ in case from the disk.
 */
export async function revealActiveFile() {
  const active = app.viewerTabs.active;
  const root = projectRoot();
  if (!active || !root) return;
  const rel = relativeTo(root, active);
  if (rel == null) {
    toast({ severity: "info", title: t("files.notInProject"), message: active });
    return;
  }
  app.layout.sidebarVisible = true;
  app.layout.sidebarView = "files";
  if (sync() || !tree.isListed("")) await listAll();
  const gen = generation;
  let dir = "";
  let target: string | null = null;
  const parts = rel.split("/");
  for (let i = 0; i < parts.length; i++) {
    const entry = tree.child(dir, parts[i]);
    if (!entry) break;
    const path = dir ? `${dir}/${entry.name}` : entry.name;
    if (i === parts.length - 1) {
      target = path;
      break;
    }
    if (tree.expand(path)) {
      refresh();
      await list(path);
      if (gen !== generation) return;
    }
    dir = path;
  }
  // Not found (e.g. just deleted): select the deepest folder reached.
  files.selected = target ?? (dir || null);
  refresh();
  files.pendingReveal = true;
}

onFilesChanged((e) => {
  if (generation !== currentProjectGeneration()) return;
  if (e.rescan) void listAll();
  else for (const dir of tree.applyChanges(e.changes)) void list(dir);
  refresh();
});

// Where paths dropped on a window with a project (or plain folder) open:
// a file of that folder shows in the viewer, like `fennec <file>:<line>`;
// anything else (a folder, a project file, a path outside) opens a new window.
import { relativeTo } from "./fileTree";

/** Files that open a project. */
export const PROJECT_EXTENSIONS = ["uproject", "sln", "slnx", "csproj", "fsproj", "vbproj"];

export function isProjectFile(path: string): boolean {
  const name = path.replace(/\\/g, "/").split("/").pop() ?? "";
  const dot = name.lastIndexOf(".");
  return dot > 0 && PROJECT_EXTENSIONS.includes(name.slice(dot + 1).toLowerCase());
}

/**
 * Whether `path` shows in the viewer of the window whose root is `root`:
 * a file (`isFile`: known to be one) under `root` that is not a project file.
 */
export function opensInViewer(root: string | null, path: string, isFile: boolean): boolean {
  return root != null && isFile && relativeTo(root, path) != null && !isProjectFile(path);
}

export interface DropPlan {
  /** Shown in the viewer, one tab each, in drop order. */
  files: string[];
  /** Opened in a new window (the first of the other paths, as before), or null. */
  window: string | null;
}

export function planDrop(root: string | null, paths: string[], isFile: (path: string) => boolean): DropPlan {
  const files = paths.filter((p) => opensInViewer(root, p, isFile(p)));
  const others = paths.filter((p) => !files.includes(p));
  return { files, window: others[0] ?? null };
}

/**
 * Folders (relative to `root`, `/`-separated, "" = root) to list to know
 * which of `paths` are files: the parents of the paths a listing could send
 * to the viewer.
 */
export function parentsToList(root: string, paths: string[]): string[] {
  const parents = new Set<string>();
  for (const p of paths) {
    const rel = relativeTo(root, p);
    if (rel == null || isProjectFile(p)) continue;
    const slash = rel.lastIndexOf("/");
    parents.add(slash < 0 ? "" : rel.slice(0, slash));
  }
  return [...parents];
}

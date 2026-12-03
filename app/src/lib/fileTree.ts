// State of the Files view: which folders are expanded and their listings.
// Only the root and expanded folders are kept (spec, "Memory use"); folders
// are listed on expand and re-listed when the watcher reports changes in
// them. Paths are relative to the project root, `/`-separated, "" = root.
// No Svelte here: `files.svelte.ts` drives it and bumps a version counter.

/** One entry of a listed folder (`files_list_folder`). */
export interface TreeEntry {
  name: string;
  isDir: boolean;
  /** Excluded (ignore files, default or user globs): dimmed, never searched. */
  excluded: boolean;
  /** OneDrive placeholder not stored locally: never read it implicitly. */
  cloudOnly: boolean;
}

/** A change reported by the watcher (`filesChanged` event). */
export interface FileChange {
  path: string;
  kind: "created" | "modified" | "removed";
}

/** One visible row of the tree. */
export interface TreeRow extends TreeEntry {
  path: string;
  depth: number;
  expanded: boolean;
  /** Expanded, listing not arrived yet. */
  loading: boolean;
}

/** Most expanded folders remembered per project. */
export const MAX_EXPANDED = 500;

export function joinPath(dir: string, name: string): string {
  return dir ? `${dir}/${name}` : name;
}

export function parentOf(path: string): string {
  const i = path.lastIndexOf("/");
  return i < 0 ? "" : path.slice(0, i);
}

function isUnder(path: string, dir: string): boolean {
  return path.startsWith(dir + "/");
}

/** Folders containing `path`, outermost first (root excluded). */
export function ancestors(path: string): string[] {
  const parts = path.split("/");
  const out: string[] = [];
  for (let i = 1; i < parts.length; i++) out.push(parts.slice(0, i).join("/"));
  return out;
}

function depthOf(path: string): number {
  return path === "" ? -1 : path.split("/").length - 1;
}

function normalize(p: string): string {
  return p.replace(/\\/g, "/").replace(/\/+$/, "");
}

/** `abs` relative to `root` (Windows: case and slashes ignored), or null outside it. */
export function relativeTo(root: string, abs: string): string | null {
  const r = normalize(root);
  const a = normalize(abs);
  if (a.length <= r.length + 1 || a[r.length] !== "/" || a.slice(0, r.length).toLowerCase() !== r.toLowerCase()) return null;
  return a.slice(r.length + 1);
}

/** Whether `p` is a Windows path with a drive letter or a UNC path. */
export function isAbsolute(p: string): boolean {
  return /^[A-Za-z]:[\\/]/.test(p) || /^[\\/]{2}/.test(p);
}

/** Absolute Windows path of `rel` under `root`; `rel` already absolute (an engine header) is kept. */
export function toAbsolute(root: string, rel: string): string {
  if (isAbsolute(rel)) return rel.replace(/\//g, "\\");
  const r = root.replace(/[\\/]+$/, "");
  return rel ? `${r}\\${rel.replace(/\//g, "\\")}` : r;
}

const BINARY_EXTENSIONS = new Set(
  (
    "uasset umap uexp ubulk upk pak ucas utoc ushaderbytecode " +
    "png jpg jpeg gif bmp tga psd ico cur webp avif heic exr hdr dds ktx tif tiff xcf " +
    "wav mp3 ogg flac aac m4a wma mp4 mov avi webm mkv bik bk2 " +
    "fbx blend max mb 3ds glb abc " +
    "exe dll pdb lib obj o a so dylib exp ilk idb pch ipch ifc res " +
    "zip 7z rar gz tgz tar bz2 xz nupkg jar class wasm " +
    "ttf otf ttc woff woff2 pdf doc docx xls xlsx ppt pptx " +
    "db sqlite bin dat cache"
  ).split(" "),
);

/** Binary by extension: such files never open in the viewer from the tree. */
export function isBinaryName(name: string): boolean {
  const dot = name.lastIndexOf(".");
  return dot > 0 && BINARY_EXTENSIONS.has(name.slice(dot + 1).toLowerCase());
}

/** Expanded folders from a saved layout: valid relative paths whose parents are all expanded. */
export function sanitizeExpandedFolders(saved: unknown): string[] {
  if (!Array.isArray(saved)) return [];
  const valid = new Set<string>();
  for (const p of saved) {
    if (typeof p !== "string" || p === "" || p.includes("\\") || p.includes(":") || p.startsWith("/")) continue;
    const parts = p.split("/");
    if (parts.some((x) => x === "" || x === "." || x === "..")) continue;
    valid.add(p);
  }
  return [...valid].filter((p) => ancestors(p).every((a) => valid.has(a))).slice(0, MAX_EXPANDED);
}

export class FileTree {
  /** Expanded folders; the root is always shown. */
  private expanded = new Set<string>();
  /** Listings of the root and of expanded folders. */
  private listings = new Map<string, TreeEntry[]>();

  /** Forgets everything and expands `folders` (already sanitized), nothing listed. */
  restore(folders: readonly string[]) {
    this.expanded = new Set(folders);
    this.listings.clear();
  }

  isExpanded(path: string): boolean {
    return this.expanded.has(path);
  }

  isListed(path: string): boolean {
    return this.listings.has(path);
  }

  /** Root or expanded: its listing is kept. */
  private isShown(dir: string): boolean {
    return dir === "" || this.expanded.has(dir);
  }

  /** Expands a folder. True if it must be listed. */
  expand(path: string): boolean {
    this.expanded.add(path);
    return !this.listings.has(path);
  }

  /** Collapses a folder and forgets everything below it. */
  collapse(path: string) {
    if (path === "") {
      this.restore([]);
      return;
    }
    for (const p of [...this.expanded]) if (p === path || isUnder(p, path)) this.expanded.delete(p);
    for (const p of [...this.listings.keys()]) if (p === path || isUnder(p, path)) this.listings.delete(p);
  }

  /** A listing arrived. Ignored if the folder was collapsed meanwhile. */
  setListing(dir: string, entries: TreeEntry[]) {
    if (!this.isShown(dir)) return;
    this.listings.set(dir, entries);
    // Expanded subfolders that are gone (or became files) are forgotten.
    const dirs = new Set(entries.filter((e) => e.isDir).map((e) => joinPath(dir, e.name)));
    for (const p of [...this.expanded]) if (parentOf(p) === dir && !dirs.has(p)) this.collapse(p);
  }

  /** Listing failed (folder gone, access denied): collapse it. */
  listingFailed(dir: string) {
    if (dir === "") this.listings.set("", []);
    else this.collapse(dir);
  }

  /** Root then expanded folders, parents before children: everything to (re)list. */
  foldersToList(): string[] {
    return ["", ...this.expandedList()];
  }

  /** Expanded folders, parents before children (saved in the layout). */
  expandedList(): string[] {
    return [...this.expanded].sort((a, b) => depthOf(a) - depthOf(b) || (a < b ? -1 : a > b ? 1 : 0));
  }

  /** Entry `name` of a listed folder, ignoring case (paths from compilers may differ in case). */
  child(dir: string, name: string): TreeEntry | undefined {
    const lower = name.toLowerCase();
    return this.listings.get(dir)?.find((e) => e.name === name) ?? this.listings.get(dir)?.find((e) => e.name.toLowerCase() === lower);
  }

  /**
   * Applies watcher changes. Returns the listed folders to list again: the
   * parent of every changed path, and a changed folder itself if expanded.
   * Removed expanded folders are collapsed.
   */
  applyChanges(changes: readonly FileChange[]): string[] {
    const dirs = new Set<string>();
    for (const c of changes) {
      if (c.kind === "removed" && this.expanded.has(c.path)) this.collapse(c.path);
      else if (c.kind !== "removed" && this.expanded.has(c.path)) dirs.add(c.path);
      const parent = parentOf(c.path);
      if (this.isShown(parent) && this.listings.has(parent)) dirs.add(parent);
    }
    return [...dirs].filter((d) => this.isShown(d));
  }

  /** Visible rows, depth first. */
  rows(): TreeRow[] {
    const out: TreeRow[] = [];
    const walk = (dir: string, depth: number) => {
      for (const e of this.listings.get(dir) ?? []) {
        const path = joinPath(dir, e.name);
        const expanded = e.isDir && this.expanded.has(path);
        out.push({ ...e, path, depth, expanded, loading: expanded && !this.listings.has(path) });
        if (expanded) walk(path, depth + 1);
      }
    };
    walk("", 0);
    return out;
  }
}

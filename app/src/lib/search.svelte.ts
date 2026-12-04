// The Search view's state, wired to the backend: debounced queries, one
// search at a time (a new one cancels the last), streamed results.
// Loaded with the Search view (or Ctrl+Shift+F), not at startup.
import { explainTarget } from "./explain.svelte";
import { toAbsolute } from "./fileTree";
import { api, type SearchSummary, type SemanticHit } from "./ipc";
import { SearchResults, type ResultRow } from "./searchResults";
import { currentProjectGeneration, navigate, onSearchEvent, projectRoot, type SearchEvent } from "./state.svelte";

export const DEBOUNCE_MS = 300;

/** Reactive face of the search: the view binds the fields and reads the rest. */
export const search = $state({
  query: "",
  regex: false,
  matchCase: false,
  wholeWord: false,
  include: "",
  exclude: "",
  /** Search the engine's public headers too; off at each start. */
  includeEngine: false,
  showGlobs: false,
  running: false,
  /** Invalid pattern or glob, as reported by the backend. */
  error: null as string | null,
  summary: null as SearchSummary | null,
  /** Live counts while results arrive. */
  matches: 0,
  files: 0,
  /** Bumped when the rows change (they are not reactive themselves). */
  version: 0,
  /** Bumped to make the view focus the query field. */
  focus: 0,
});

/** Semantic mode: one query at a time, sent on Enter. */
export const semantic = $state({
  running: false,
  error: null as string | null,
  hits: null as SemanticHit[] | null,
  /** The query was sent as a question (Ask): its first hits were given to the model. */
  asked: false,
});
let semanticSeq = 0;

const results = new SearchResults();

/** Ids are unique per window load, so a search still running from before a reload is ignored. */
let seq = Date.now();
let currentId = 0;
let timer: ReturnType<typeof setTimeout> | undefined;
let generation = currentProjectGeneration();

function bump() {
  search.matches = results.matches;
  search.files = results.fileCount;
  search.version++;
}

function reset() {
  results.clear();
  search.summary = null;
  search.error = null;
  search.running = false;
  bump();
}

function onEvent(e: SearchEvent) {
  if (e.id !== currentId) return;
  if (e.type === "searchResults") {
    results.add(e.files);
  } else {
    search.running = false;
    search.summary = e.summary;
  }
  bump();
}

onSearchEvent(onEvent);

/** A new project or folder: results of the old one are dropped. */
export function syncProject() {
  if (generation === currentProjectGeneration()) return;
  generation = currentProjectGeneration();
  clearTimeout(timer);
  currentId = 0;
  reset();
  semanticSeq++;
  semantic.running = false;
  semantic.error = null;
  semantic.hits = null;
  semantic.asked = false;
}

/**
 * Sends the query as a question (Ask, Ctrl+Enter in Semantic mode): the AI
 * panel answers it from the first chunks of the semantic search, and the
 * list shows that search, the chunks given to the model marked.
 */
export function askQuestion() {
  const text = search.query.trim();
  if (!text || !projectRoot()) return;
  void explainTarget({ kind: "question", text });
  void runSemantic(true);
}

/** Sends the query as a semantic search (Enter in Semantic mode; `asked` for Ask). */
export async function runSemantic(asked = false) {
  syncProject();
  const id = ++semanticSeq;
  const query = search.query.trim();
  semantic.error = null;
  semantic.asked = asked;
  if (!query || !projectRoot()) {
    semantic.running = false;
    semantic.hits = null;
    return;
  }
  semantic.running = true;
  try {
    const hits = await api.semanticSearch(query);
    if (id !== semanticSeq) return;
    semantic.hits = hits;
  } catch (e) {
    if (id !== semanticSeq) return;
    semantic.hits = null;
    semantic.error = String(e);
  } finally {
    if (id === semanticSeq) semantic.running = false;
  }
}

/** Runs the search after the debounce delay (typing). */
export function scheduleSearch() {
  clearTimeout(timer);
  timer = setTimeout(runSearch, DEBOUNCE_MS);
}

/** Runs the search now (Enter, option toggles). */
export async function runSearch() {
  clearTimeout(timer);
  syncProject();
  const id = ++seq;
  currentId = id;
  reset();
  if (!search.query || !projectRoot()) {
    currentId = 0;
    await api.cancelSearch().catch(() => {});
    return;
  }
  search.running = true;
  try {
    await api.search(id, {
      pattern: search.query,
      regex: search.regex,
      matchCase: search.matchCase,
      wholeWord: search.wholeWord,
      include: search.include,
      exclude: search.exclude,
      includeEngine: search.includeEngine,
    });
  } catch (e) {
    if (id !== currentId) return;
    search.running = false;
    search.error = String(e);
  }
}

export function resultRows(): readonly ResultRow[] {
  return results.rows();
}

export function toggleFile(path: string) {
  results.toggle(path);
  bump();
}

export function toggleAllFiles() {
  results.toggleAll();
  bump();
}

export function allCollapsed(): boolean {
  return results.allCollapsed();
}

export function openMatch(path: string, line: number, column: number) {
  const root = projectRoot();
  if (root) navigate(toAbsolute(root, path), line, column);
}

export function absolute(path: string): string {
  const root = projectRoot();
  return root ? toAbsolute(root, path) : path;
}

/** Ctrl+Shift+F: the view focuses and selects the query. */
export function focusSearch() {
  search.focus++;
}

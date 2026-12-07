import type { DirEntry, FileEntry, FileMeta, FormatInfo, IndexStatus, SearchResult } from "../../lib/ipc";
import { parentOf, type Column } from "../../components/columns/model";

export type SearchScope = "dir" | "all";

export interface State {
  root: string | null;
  rootIsArchive: boolean;

  columns: Column[];
  activeColumn: number;

  dir: string | null;
  parent: string | null;
  dirs: DirEntry[];
  files: FileEntry[];
  hiddenFiles: number;
  warnings: string[];
  listingPhase: "idle" | "loading" | "ready" | "error";
  listingError: string | null;

  history: string[];
  historyIndex: number;

  previewPath: string | null;
  previewIsDir: boolean;
  selectedPath: string | null;
  selectedPaths: string[];
  meta: FileMeta | null;
  metaPhase: "idle" | "loading" | "ready" | "error";

  openedPath: string | null;
  openedViewer: string | null;

  columnWidths: number[];

  availableFormats: FormatInfo[];
  formatFilter: string[];
  query: string;
  scope: SearchScope;
  search: SearchResult | null;
  searchPhase: "idle" | "loading" | "ready" | "error";
  index: IndexStatus;

  cacheEpoch: number;
}

export interface Actions {
  openRoot(): Promise<void>;
  openArchive(): Promise<void>;
  navigate(path: string): Promise<void>;
  back(): void;
  forward(): void;
  up(): Promise<void>;
  reload(): Promise<void>;

  selectRow(index: number, path: string): void;
  selectSibling(delta: number): void;
  enterRow(index: number): void;
  setActiveColumn(index: number): void;

  select(path: string | null): void;
  open(path: string): void;
  unpin(): void;
  close(): void;
  setViewerTab(id: string): void;

  setColumnWidth(index: number, width: number): void;

  loadFormats(): Promise<void>;
  toggleFormat(ext: string): void;
  clearFormats(): void;
  setQuery(query: string): void;
  setScope(scope: SearchScope): void;
  refreshIndex(): void;
  refreshCache(): Promise<void>;
}

export type LibraryState = State & Actions;

export const EMPTY_INDEX: IndexStatus = { state: "idle", count: 0, root: null, error: null };
export const SEARCH_DEBOUNCE = 180;
export const INDEX_POLL = 400;
export const COLUMN_WIDTH = 240;
export const WIDTH_KEY = "vw-column-widths";

export function loadWidths(): number[] {
  try {
    const raw = localStorage.getItem(WIDTH_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed.filter((value) => typeof value === "number") : [];
  } catch {
    return [];
  }
}

export function saveWidths(widths: number[]) {
  try {
    localStorage.setItem(WIDTH_KEY, JSON.stringify(widths.slice(0, 16)));
  } catch {
    /* ignore */
  }
}

export const initialState: State = {
  root: null,
  rootIsArchive: false,
  columns: [],
  activeColumn: 0,
  dir: null,
  parent: null,
  dirs: [],
  files: [],
  hiddenFiles: 0,
  warnings: [],
  listingPhase: "idle",
  listingError: null,
  history: [],
  historyIndex: -1,
  previewPath: null,
  previewIsDir: false,
  selectedPath: null,
  selectedPaths: [],
  meta: null,
  metaPhase: "idle",
  openedPath: null,
  openedViewer: null,
  columnWidths: loadWidths(),
  availableFormats: [],
  formatFilter: [],
  query: "",
  scope: "all",
  search: null,
  searchPhase: "idle",
  index: EMPTY_INDEX,
  cacheEpoch: 0,
};

export function mirror(columns: Column[]): Partial<State> {
  const last = columns[columns.length - 1];
  if (!last) return {};
  const dirs: DirEntry[] = last.entries
    .filter((row) => row.isDir)
    .map((row) => ({ path: row.path, name: row.name, kind: row.kind }));
  const files: FileEntry[] = last.entries
    .filter((row) => !row.isDir)
    .map((row) => ({
      path: row.path,
      name: row.name,
      ext: row.ext,
      size: row.size,
      mtimeMs: row.mtimeMs,
      kind: row.kind ?? "text",
      label: row.label,
      icon: row.icon,
      viewers: row.viewers,
      hasThumb: row.hasThumb,
    }));

  return {
    dir: last.dir,
    parent: parentOf(last.dir),
    dirs,
    files,
    hiddenFiles: last.hiddenFiles,
    warnings: last.warnings,
    listingPhase: last.phase,
    listingError: last.error,
    activeColumn: columns.length - 1,
  };
}

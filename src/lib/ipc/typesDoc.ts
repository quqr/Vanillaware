// Shared DTO types: library listing, document tree, asm/pseudo, bbs layout, index.

export type Kind =
  | "texture"
  | "animation"
  | "scene"
  | "model"
  | "script"
  | "text"
  | "list"
  | "grid"
  | "audio"
  | "video"
  | "archive";

export type GameId = "unicorn_overlord" | "thirteen_sentinels" | "unknown";

export interface GameProfile {
  id: GameId;
  label: string;

  mbsTag: string | null;
  confidence: number;
  evidence: string[];
}

export interface FormatInfo {
  ext: string;
  kind: Kind;
  kindLabel: string;
  label: string;
  icon: string;
  viewers: string[];
  hasThumb: boolean;
}

export interface DirEntry {
  path: string;
  name: string;
  kind?: Kind | null;
}

export interface ArchiveSummary {
  path: string;
  magic: string;
  version: number;
  revision: number;
  align: number;
  fileSize: number;
  entries: number;
  directories: number;
  declaredFiles: number;
  totalExtract: number;
  compressed: number;
  outOfRange: number;
  tocOffset: number;
  contentOffset: number;
  headerEncrypted: boolean;
  tocEncrypted: boolean;
}

export interface ArchiveCacheInfo {
  usedBytes: number;
  budgetBytes: number;
  root: string | null;
}

export interface FileEntry {
  path: string;
  name: string;

  ext: string;
  size: number;
  mtimeMs: number;
  kind: Kind;

  label: string;

  icon: string;

  viewers: string[];
  hasThumb: boolean;
}

export interface DirListing {
  path: string;
  parent: string | null;
  dirs: DirEntry[];
  files: FileEntry[];

  hiddenFiles: number;
  warnings: string[];
}

export interface RelatedFile {
  path: string;
  name: string;
  ext: string;
  kind: Kind;
  label: string;
}

export interface FileMeta {
  entry: FileEntry;
  related: RelatedFile[];
}

export type DocNodeKind = "root" | "struct" | "array" | "field" | "bytes" | "text" | "opaque";
export type DocMark = "note" | "warn" | "error";

export interface DocNode {
  id: number;
  parent: number | null;
  key: string | null;
  name: string;
  kind: DocNodeKind;
  value: string | null;
  offset: number | null;
  len: number | null;
  mark: DocMark | null;
  childCount: number;
}

export interface DocCheck {
  id: string;
  label: string;
  ok: boolean;
  detail: string | null;
}

export interface Doc {
  handle: number;
  path: string;
  ext: string;
  label: string;
  size: number;
  totalNodes: number;
  buildMs: number;
  complete: boolean;
  truncated: boolean;
  checks: DocCheck[];
  warnings: string[];
  root: number;
}

export interface DocPage {
  handle: number;
  node: number;
  offset: number;
  total: number;
  items: DocNode[];
}

export interface DocOpen {
  doc: Doc;
  page: DocPage;
}

export interface AsmFunction {
  index: number;
  name: string;
  ret: string;
  params: number;
  bytecode: number;
}

export interface AsmLine {
  index: number;
  op: string;
  args: string[];
  note: string | null;
  target: number | null;
}

export interface Asm {
  functions: AsmFunction[];
  selected: number;
  lines: AsmLine[];
}

export interface Pseudo {
  text: string;
}

export interface BbsObject {
  mbs: number;
  ftx: number;
  kind: number;
  group: number;
  pos: [number, number, number];
  rot: number;
  scale: [number, number];
  color: number;
  id: number;
}

export interface BbsZone {
  id: number;
  quad: [[number, number], [number, number], [number, number], [number, number]];
  dist: number;
}

export interface BbsRoute {
  slot: number;
  local: number;
  pos: [number, number, number];
  kind: number;
  next: number;
}

export interface BbsLayout {
  bbox: [number, number, number, number];
  counts: number[];
  mbsNames: string[];
  ftxNames: string[];
  objects: BbsObject[];
  zones: BbsZone[];
  routes: BbsRoute[];
}


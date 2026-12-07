// Shared DTO types: 3D viz, frames, scenes, audio/video, content, field, dialogue.

import type { Kind } from "./typesDoc";

export interface VizReference {
  path: string;
  ext: string;
  role: string;
  status: string;
}

export interface VizSubRange {
  start: number;
  count: number;
  material: number;

  page: number;

  rgba: [number, number, number, number];

  texRef: number;
}

export interface VizMesh {
  positions: number[];
  indices: number[];

  uvs: number[];
  bounds: [number, number, number, number, number, number];
  subRanges: VizSubRange[];
}

export interface VizNode {
  id: number;
  parent: number | null;
  name: string;
  kind: string;
  transform: number[];
  mesh: VizMesh | null;

  meshRef: number | null;
  reference: VizReference | null;
}

export interface VizScene {
  bounds: [number, number, number, number, number, number];
  nodes: VizNode[];
  references: VizReference[];
  truncated: boolean;
}

export interface GraphNode {
  id: number;
  label: string;
  kind: string;
  detail: string | null;
  path: string | null;
  offset: number | null;

  status: string | null;
}

export interface GraphEdge {
  from: number;
  to: number;
  label: string;
}

export interface FileGraph {
  nodes: GraphNode[];
  edges: GraphEdge[];
  truncated: boolean;
}

export interface FmsText {
  encoding: number;
  count: number;
  strings: string[];
}

export interface IndexedFile {
  path: string;
  name: string;
  ext: string;
  kind: Kind;
  label: string;
  icon: string;
  viewers: string[];
}

export interface SearchResult {
  items: IndexedFile[];
  truncated: boolean;
  total: number;
}

export type IndexState = "idle" | "building" | "ready" | "failed";

export interface IndexStatus {
  state: IndexState;
  count: number;
  root: string | null;
  error: string | null;
}

export interface FrameMeta {
  index: number;
  width: number;
  height: number;
  format: number;
  formatName: string;
  channels: number;
}

export interface FrameList {
  path: string;
  count: number;
  frames: FrameMeta[];
}

export interface CacheInfo {
  root: string;
  entries: number;
  bytes: number;
  hits: number;
  misses: number;
}

export interface AtlasFrame {
  texId: number;
  width: number;
  height: number;
  format: number;
  formatName: string;
  channels: number;
}

export interface SceneLayer {
  flags: string;
  dst: number[];
  src: number[] | null;
  texId: number | null;
  blendId: number;
  colorId: number;
  fog: string[] | null;
  colorize: string | null;
  attribute: string[] | null;
}

export interface SceneKeyframe {
  name: string;
  flags: string;
  layers: (SceneLayer | null)[];
}

export interface SceneHitbox {
  name: string;
  layers: ({ flags: string; quad: number[] } | null)[];
}

export interface SceneAttach {
  kind: string;
  id: number;
}

export interface SceneFrame {
  time: number;
  flags: string;
  attach: SceneAttach | null;
  color: string | null;
  matrix: number[];
  move: number[];
  rotate: number[];
  scale: number[];
  inRate: number;
  matrixMixId: number;
  dstQuadMixId: number;
  fogQuadMixId: number;
  hitQuadMixId: number;
}

export interface SceneAnimation {
  id: number;
  name: string;
  loopId: number;
  frames: SceneFrame[];
}

export interface SceneSkeleton {
  name: string;
  bones: SceneAttach[];
}

export interface Scene {
  mbsPath: string;
  tag: string;
  atlas: AtlasFrame[];
  keyframe: (SceneKeyframe | null)[];
  hitbox: (SceneHitbox | null)[];
  animations: SceneAnimation[];
  skeletons: SceneSkeleton[];
  selfCheck: string[];
}

export interface ConvertResult {
  mbsPath: string;
  tag: string;
  quad: unknown;
  selfCheck: string[];
}

export interface AudioTrack {
  index: number;
  name: string;
  cueId: number;
  /** HCA / Opus / ADX … */
  codec: string;

  playable: boolean;

  stream: boolean;
  bytes: number;
}

export interface AudioCodecCount {
  codec: string;
  count: number;
}

export interface AudioBundle {
  container: string;
  source: string;
  tracks: AudioTrack[];
  codecs: AudioCodecCount[];
  external: string[];
  warnings: string[];
}

export interface AudioClip {

  codec: string;
  sampleRate: number;
  channels: number;
  frames: number;
  durationMs: number;

  stride: number;
  skip: number;
  bytes: number;
}

export interface UsmVideo {
  width: number;
  height: number;
  /** avc1.640028 */
  codec: string;
  profile: number;
  level: number;
  fps: number;
  frames: number;
  durationMs: number;

  sps: string;
  pps: string;
  /** adx / hca / none */
  audio: string;
  chunks: number;
  streamBytes: number;
  keyframes: number[];
  frameSizes: number[];
}

export interface ContentSection {
  title: string;
  columns: string[];
  rows: string[][];

  total: number;
}

export interface ContentSeries {
  label: string;
  points: number[];
  note: string | null;
}

export interface Content {
  title: string;
  note: string | null;
  sections: ContentSection[];
  series: ContentSeries | null;
  text: string[] | null;
  /** `data:image/png;base64,...` */
  image: string | null;

  imageNote: string | null;
}

export interface FieldProp {
  name: string;
  count: number;
}

export interface FieldOverview {
  image: string | null;
  span: [number, number, number, number];
}

export interface FieldMap {
  name: string;
  group: string;
  files: string[];
  layers: number;
  models: number;
  props: FieldProp[];
  tiles: number;
  window: [number, number, number, number];
}

export interface DialoguePool {
  path: string | null;
  strings: number;
}

export interface DialogueStats {
  entries: number;
  commands: number;
  textCommands: number;
  uniqueIds: number;
  missingText: number;
}

export interface DialogueLine {
  at: number;
  opcode: number;
  textId: number | null;
  speaker: string | null;
  voice: number | null;
  text: string | null;
}

export interface DialogueEntry {
  index: number;
  name: string;
  group: number;
  link: number;
  kind: number;
  offset: number;
  commands: number;
  lines: DialogueLine[];
}

export interface Dialogue {
  entries: DialogueEntry[];
  stats: DialogueStats;
  pool: DialoguePool;
  warnings: string[];
}


import { invoke } from "@tauri-apps/api/core";
import type {
  ArchiveCacheInfo,
  ArchiveSummary,
  Asm,
  BbsLayout,
  DirListing,
  DocOpen,
  DocPage,
  FileMeta,
  FormatInfo,
  GameProfile,
  Pseudo,
} from "./typesDoc";
import type {
  AudioBundle,
  AudioClip,
  CacheInfo,
  Content,
  ConvertResult,
  Dialogue,
  FieldMap,
  FieldOverview,
  FileGraph,
  FmsText,
  FrameList,
  IndexStatus,
  Scene,
  SearchResult,
  UsmVideo,
  VizScene,
} from "./typesMedia";

export const api = {
  listDir: (path: string) => invoke<DirListing>("list_dir", { path }),
  archiveSummary: (path: string) => invoke<ArchiveSummary>("archive_summary", { path }),
  archiveExport: (path: string, outPath: string) =>
    invoke<number>("archive_export", { path, outPath }),
  archiveCacheInfo: () => invoke<ArchiveCacheInfo>("archive_cache_info"),
  archiveCacheClear: () => invoke<ArchiveCacheInfo>("archive_cache_clear"),
  listFormats: () => invoke<FormatInfo[]>("list_formats"),
  detectProfile: (root: string) => invoke<GameProfile>("detect_profile", { root }),
  openDoc: (path: string, tag?: string) => invoke<DocOpen>("open_doc", { path, tag }),
  docChildren: (handle: number, node: number, offset?: number, limit?: number) =>
    invoke<DocPage>("doc_children", { handle, node, offset, limit }),
  docAsm: (path: string, fn?: number) => invoke<Asm>("doc_asm", { path, function: fn }),
  docPseudo: (path: string, fn?: number) =>
    invoke<Pseudo>("doc_pseudo", { path, function: fn }),
  docLayout: (path: string) => invoke<BbsLayout>("doc_layout", { path }),
  docText: (path: string) => invoke<FmsText>("doc_text", { path }),
  docMesh: (path: string) => invoke<VizScene>("doc_mesh", { path }),
  docScene: (path: string) => invoke<VizScene>("doc_scene", { path }),
  docGraph: (path: string) => invoke<FileGraph>("doc_graph", { path }),
  fileMeta: (path: string) => invoke<FileMeta>("file_meta", { path }),
  fileThumb: (path: string) => invoke<ArrayBuffer>("file_thumb", { path }),
  readFileHead: (path: string, maxBytes: number) =>
    invoke<ArrayBuffer>("read_file_head", { path, maxBytes }),

  startIndex: (root: string) => invoke<IndexStatus>("start_index", { root }),
  indexStatus: () => invoke<IndexStatus>("index_status"),
  searchFiles: (query: string, limit?: number) =>
    invoke<SearchResult>("search_files", { query, limit }),

  listFrames: (path: string) => invoke<FrameList>("list_frames", { path }),
  getThumbPng: (path: string, index: number) =>
    invoke<ArrayBuffer>("get_thumb_png", { path, index }),
  getFramePng: (path: string, index: number) =>
    invoke<ArrayBuffer>("get_frame_png", { path, index }),

  previewScene: (path: string, tag: string) => invoke<Scene>("preview_scene", { path, tag }),
  getAtlasPng: (path: string, texId: number) =>
    invoke<ArrayBuffer>("get_atlas_png", { path, texId }),
  convertMbs: (path: string, tag: string) => invoke<ConvertResult>("convert_mbs", { path, tag }),
  exportQuad: (path: string, tag: string, outPath: string) =>
    invoke<number>("export_quad", { path, tag, outPath }),

  audioBundle: (path: string) => invoke<AudioBundle>("audio_bundle", { path }),
  audioClipInfo: (path: string, index: number) =>
    invoke<AudioClip>("audio_clip_info", { path, index }),
  audioClipData: (path: string, index: number) =>
    invoke<ArrayBuffer>("audio_clip_data", { path, index }),

  contentOpen: (path: string) => invoke<Content>("content_open", { path }),
  fieldMaps: (path: string) => invoke<FieldMap[]>("field_maps", { path }),
  fieldRender: (
    path: string,
    layer: string | null,
    x0: number | null,
    width: number,
    mode?: string,
    clock?: number,
    terrain?: boolean,
    fog?: boolean,
    side?: number,
  ) =>
    invoke<Content>("field_render", {
      path,
      layer,
      x0,
      width,
      mode: mode ?? null,
      clock: clock ?? 0,
      terrain: terrain ?? false,
      fog: fog ?? true,
      side: side ?? null,
    }),
  fieldOverview: (path: string, layer: string | null) =>
    invoke<FieldOverview>("field_overview", { path, layer }),

  dialogueOpen: (path: string) => invoke<Dialogue>("dialogue_open", { path }),

  usmVideoInfo: (path: string) => invoke<UsmVideo>("usm_video_info", { path }),
  usmVideoGop: (path: string, gop: number) =>
    invoke<ArrayBuffer>("usm_video_gop", { path, gop }),

  getCacheInfo: () => invoke<CacheInfo>("get_cache_info"),
  clearThumbCache: () => invoke<CacheInfo>("clear_thumb_cache"),
};

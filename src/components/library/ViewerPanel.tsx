import { useEffect, useRef, useState } from "react";

import { t, type MsgKey } from "../../i18n";
import { useLibraryStore } from "../../store/libraryStore";
import { TAGS, useAppStore, type TagId } from "../../store/appStore";
import { formatBytes } from "../../lib/format";
import type { FileEntry } from "../../lib/ipc";
import { ArchiveOverview } from "../viewers/ArchiveOverview";
import { AsmViewer } from "../viewers/AsmViewer";
import { AtlasViewer } from "../viewers/AtlasViewer";
import { AudioViewer } from "../viewers/AudioViewer";
import { BbsLayoutViewer } from "../viewers/BbsLayoutViewer";
import { AnimationViewer } from "../viewers/AnimationViewer";
import { ContentViewer } from "../viewers/ContentViewer";
import { DialogueViewer } from "../viewers/DialogueViewer";
import { DocViewer } from "../viewers/DocViewer";
import { FmdMeshViewer } from "../viewers/FmdMeshViewer";
import { FmsTableViewer } from "../viewers/FmsTableViewer";
import { FieldViewer } from "../viewers/FieldViewer";
import { HexViewer } from "../viewers/HexViewer";
import { OsbSceneViewer } from "../viewers/OsbSceneViewer";
import { RefGraphViewer } from "../viewers/RefGraphViewer";
import { VideoViewer } from "../viewers/VideoViewer";

const VIEWERS: Record<
  string,
  { labelKey: MsgKey; render: (entry: FileEntry, tag: string) => React.ReactNode }
> = {
  asm: { labelKey: "viewer.asm", render: (entry) => <AsmViewer entry={entry} /> },
  atlas: { labelKey: "viewer.atlas", render: (entry) => <AtlasViewer entry={entry} /> },
  animation: { labelKey: "viewer.animation", render: (entry, tag) => <AnimationViewer entry={entry} tag={tag} /> },
  audio: { labelKey: "viewer.audio", render: (entry) => <AudioViewer entry={entry} /> },
  content: { labelKey: "viewer.content", render: (entry) => <ContentViewer entry={entry} /> },
  dialogue: { labelKey: "viewer.dialogue", render: (entry) => <DialogueViewer entry={entry} /> },
  doc: { labelKey: "viewer.doc", render: (entry, tag) => <DocViewer entry={entry} tag={tag} /> },
  layout: { labelKey: "viewer.layout", render: (entry) => <BbsLayoutViewer entry={entry} /> },
  mesh: { labelKey: "viewer.mesh", render: (entry) => <FmdMeshViewer entry={entry} /> },
  scene: { labelKey: "viewer.scene", render: (entry) => <OsbSceneViewer entry={entry} /> },
  graph: { labelKey: "viewer.graph", render: (entry) => <RefGraphViewer entry={entry} /> },
  text: { labelKey: "viewer.text", render: (entry) => <FmsTableViewer entry={entry} /> },
  field: { labelKey: "viewer.field", render: (entry) => <FieldViewer entry={entry} /> },
  hex: { labelKey: "viewer.hex", render: (entry) => <HexViewer entry={entry} /> },
  video: { labelKey: "viewer.video", render: (entry) => <VideoViewer entry={entry} /> },
};

const KIND_LABEL: Record<string, MsgKey> = {
  texture: "kind.texture",
  animation: "kind.animation",
  scene: "kind.scene",
  model: "kind.model",
  script: "kind.script",
  text: "kind.text",
  list: "kind.list",
  grid: "kind.grid",
  audio: "kind.audio",
  video: "kind.video",
  archive: "kind.archive",
};

export function ViewerPanel() {
  const openedPath = useLibraryStore((s) => s.openedPath);
  const openedViewer = useLibraryStore((s) => s.openedViewer);
  const meta = useLibraryStore((s) => s.meta);
  const metaPhase = useLibraryStore((s) => s.metaPhase);
  const columns = useLibraryStore((s) => s.columns);
  const open = useLibraryStore((s) => s.open);
  const setViewerTab = useLibraryStore((s) => s.setViewerTab);
  const tag = useAppStore((s) => s.tag);
  const setTag = useAppStore((s) => s.setTag);
  const [dirTab, setDirTab] = useState<"overview" | "hex">("overview");

  if (!openedPath) {
    return (
      <aside className="flex flex-1 items-center justify-center p-4 text-sm text-base-content/50" role="status">
        {t("viewer.noSelection")}
      </aside>
    );
  }

  const row = columns
    .flatMap((column) => column.entries)
    .find((entry) => entry.path === openedPath);
  const name = openedPath.split(/[\\/]/).pop() ?? openedPath;

  if (row?.isDir) {
    const isArchive = row.kind === "archive";
    const probe: FileEntry | null = isArchive
      ? {
          path: openedPath,
          name,
          ext: "cpk",
          size: 0,
          mtimeMs: 0,
          kind: "archive",
          label: "CPK",
          icon: "archive",
          viewers: ["overview", "hex"],
          hasThumb: false,
        }
      : null;

    return (
      <aside className="flex flex-1 flex-col overflow-hidden" data-viewer>
        <Header
          name={name}
          path={openedPath}
          badges={<span className="badge badge-sm">{isArchive ? t("kind.archive") : t("viewer.directory")}</span>}
        />
        {isArchive && probe ? (
          <>
            <ViewerTabs
              tabs={[
                { id: "overview", label: t("archive.overview") },
                { id: "hex", label: t("viewer.hex") },
              ]}
              active={dirTab}
              onSelect={(id) => setDirTab(id as "overview" | "hex")}
            />
            <ViewerBody labelledBy={`viewer-tab-${dirTab}`}>
              {dirTab === "overview" ? <ArchiveOverview path={openedPath} /> : <HexViewer entry={probe} />}
            </ViewerBody>
          </>
        ) : (
          <div className="p-3 text-xs text-base-content/50">{t("viewer.directoryHint")}</div>
        )}
      </aside>
    );
  }

  const entry = meta?.entry ?? null;
  const activeViewer =
    entry && openedViewer && entry.viewers.includes(openedViewer)
      ? openedViewer
      : (entry?.viewers[0] ?? null);

  return (
    <aside className="flex flex-1 flex-col overflow-hidden" data-viewer>
      <Header
        name={entry?.name ?? name}
        path={openedPath}
        badges={
          entry ? (
            <>
              <span className="badge badge-sm">
                {entry.kind ? t(KIND_LABEL[entry.kind] ?? "kind.archive") : entry.label}
              </span>
              <span className="badge badge-sm badge-primary">{entry.label}</span>
              <span className="font-mono text-base-content/50">{formatBytes(entry.size)}</span>
              <span className="font-mono text-base-content/50">{formatDate(entry.mtimeMs)}</span>
            </>
          ) : null
        }
      />

      {(entry?.ext === "mbs" || entry?.ext === "mbp") && (
        <div className="border-b border-base-300 px-2 py-1.5">
          <select
            className="select select-sm w-full"
            value={tag}
            onChange={(e) => setTag(e.target.value as TagId)}
            title={t("viewer.tagHint")}
            aria-label={t("viewer.tagHint")}
          >
            {TAGS.map((id) => (
              <option key={id} value={id}>
                {id}
              </option>
            ))}
          </select>
        </div>
      )}

      {meta && meta.related.length > 0 && (
        <div className="flex flex-wrap items-center gap-1.5 border-b border-base-300 p-1.5 text-[10px]">
          <span className="text-base-content/50">{t("viewer.related")}</span>
          {meta.related.map((file) => (
            <button
              key={file.path}
              className="btn btn-xs"
              title={file.path}
              onClick={() => open(file.path)}
            >
              {file.ext.toUpperCase()} · {file.label}
            </button>
          ))}
        </div>
      )}

      {metaPhase === "loading" && (
        <div className="flex flex-1 items-center justify-center p-4 font-mono text-xs text-base-content/50">
          {t("viewer.readingMeta")}
        </div>
      )}

      {metaPhase === "error" && (
        <div className="m-2 alert alert-error alert-soft text-xs" role="alert">{t("viewer.metaFailed")}</div>
      )}

      {metaPhase === "ready" && entry && (
        <>
          <ViewerTabs
            tabs={entry.viewers.map((id) => ({
              id,
              label: VIEWERS[id] ? t(VIEWERS[id].labelKey) : id,
            }))}
            active={activeViewer ?? ""}
            onSelect={setViewerTab}
          />
          <ViewerBody labelledBy={`viewer-tab-${activeViewer ?? ""}`}>
            {(VIEWERS[activeViewer ?? ""] ?? VIEWERS.hex).render(entry, tag)}
            {activeViewer && !VIEWERS[activeViewer] && (
              <div className="p-2 font-mono text-xs text-base-content/60">
                {t("viewer.unknownViewer", { id: activeViewer })}
              </div>
            )}
          </ViewerBody>
        </>
      )}
    </aside>
  );
}

function Header({ name, path, badges }: { name: string; path: string; badges: React.ReactNode }) {
  return (
    <div className="flex flex-col gap-1.5 border-b border-base-300 p-2">
      <div className="truncate font-mono text-xs font-semibold" title={path}>
        {name}
      </div>
      <div className="flex flex-wrap items-center gap-1.5 text-[10px]">{badges}</div>
    </div>
  );
}

function ViewerTabs({
  tabs,
  active,
  onSelect,
}: {
  tabs: { id: string; label: string }[];
  active: string;
  onSelect(id: string): void;
}) {
  const refs = useRef(new Map<string, HTMLButtonElement>());

  useEffect(() => {
    const button = refs.current.get(active);
    button?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [active]);

  function onKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    const at = tabs.findIndex((tab) => tab.id === active);
    if (at < 0) return;
    const next =
      event.key === "ArrowRight"
        ? (at + 1) % tabs.length
        : event.key === "ArrowLeft"
          ? (at - 1 + tabs.length) % tabs.length
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? tabs.length - 1
              : -1;
    if (next < 0) return;
    event.preventDefault();
    refs.current.get(tabs[next].id)?.focus();
  }

  return (
    <div
      className="viewer-tabs flex min-h-9 flex-none items-stretch overflow-x-auto border-b border-base-300 px-2"
      role="tablist"
      aria-label={t("library.viewer")}
      onKeyDown={onKeyDown}
    >
      {tabs.map((tab) => (
        <button
          key={tab.id}
          ref={(node) => {
            if (node) refs.current.set(tab.id, node);
            else refs.current.delete(tab.id);
          }}
          type="button"
          id={`viewer-tab-${tab.id}`}
          className="viewer-tab shrink-0 px-2 text-xs"
          role="tab"
          aria-selected={tab.id === active}
          tabIndex={tab.id === active ? 0 : -1}
          onClick={() => onSelect(tab.id)}
        >
          {tab.label}
        </button>
      ))}
    </div>
  );
}

function ViewerBody({ labelledBy, children }: { labelledBy: string; children: React.ReactNode }) {
  return (
    <div
      className="flex min-h-0 flex-1 flex-col overflow-hidden"
      role="tabpanel"
      aria-labelledby={labelledBy}
    >
      {children}
    </div>
  );
}

function formatDate(ms: number): string {
  if (!ms) return "—";
  const date = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

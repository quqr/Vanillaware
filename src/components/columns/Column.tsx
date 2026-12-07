import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useMemo, useRef, useState } from "react";

import { formatBytes } from "../../lib/format";
import { getFileThumbUrlDeferred, noteListScroll } from "../../lib/thumbCache";
import type { Column, Row } from "./model";

interface Props {
  column: Column;
  index: number;
  width: number;
  active: boolean;
  filter: string[];
  childCountOf(path: string): number | undefined;
  onActivate(index: number): void;
  onSelect(index: number, path: string): void;
  onEnter(index: number): void;
}

const ROW_HEIGHT = 36;

export function ColumnViewColumn({
  column,
  index,
  width,
  active,
  filter,
  childCountOf,
  onActivate,
  onSelect,
  onEnter,
}: Props) {
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const visible = useMemo(
    () => column.entries.filter((row) => row.isDir || filter.length === 0 || filter.includes(row.ext)),
    [column.entries, filter],
  );

  const virtualizer = useVirtualizer({
    count: visible.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
  });

  const selected = column.selected;
  useEffect(() => {
    if (!active || !selected) return;
    const at = visible.findIndex((row) => row.path === selected);
    if (at < 0) return;
    virtualizer.scrollToIndex(at, { align: "auto" });
  }, [active, selected, visible, virtualizer]);

  const title = column.dir.split(/[\\/]/).filter(Boolean).pop() ?? column.dir;

  return (
    <div className="flex h-full flex-col" style={{ width }}>
      <div
        className="flex h-7 flex-none items-center gap-1 border-b border-base-300 px-2 text-[10px] uppercase tracking-wide text-base-content/50"
        title={column.dir}
      >
        <span className="truncate">{title}</span>
        {column.hiddenFiles > 0 && (
          <span className="ml-auto font-mono normal-case">+{column.hiddenFiles}</span>
        )}
      </div>

      {column.phase === "loading" && (
        <div className="p-3 font-mono text-[11px] text-base-content/40">...</div>
      )}

      {column.phase === "error" && (
        <div className="m-2 alert alert-error alert-soft text-[11px] break-all">{column.error}</div>
      )}

      {column.phase === "ready" && (
        <div
          ref={scrollRef}
          className="min-h-0 flex-1 overflow-y-auto overflow-x-hidden outline-none"
          onMouseDown={() => onActivate(index)}
          onScroll={() => noteListScroll()}
        >
          <div className="relative w-full" style={{ height: virtualizer.getTotalSize() }}>
            {virtualizer.getVirtualItems().map((item) => {
              const row = visible[item.index];
              return (
                <RowView
                  key={row.path}
                  row={row}
                  top={item.start}
                  selected={column.selected === row.path}
                  active={active}
                  childCount={childCountOf(row.path)}
                  onClick={() => {
                    onActivate(index);
                    onSelect(index, row.path);
                  }}
                  onDoubleClick={() => {
                    onActivate(index);
                    onSelect(index, row.path);
                    onEnter(index);
                  }}
                />
              );
            })}
          </div>
        </div>
      )}

      {column.phase === "ready" && visible.length === 0 && (
        <div className="p-3 text-[11px] text-base-content/40">—</div>
      )}
    </div>
  );
}

export function RowView({
  row,
  top,
  selected,
  active,
  childCount,
  onClick,
  onDoubleClick,
}: {
  row: Row;
  top: number;
  selected: boolean;
  active: boolean;
  childCount: number | undefined;
  onClick(): void;
  onDoubleClick(): void;
}) {
  const tone = selected
    ? active
      ? "bg-primary text-primary-content"
      : "bg-base-content/15"
    : "hover:bg-base-content/5";

  return (
    <div
      className={`absolute left-0 flex w-full cursor-default select-none items-center gap-2 px-2 text-[12px] ${tone}`}
      style={{ top, height: ROW_HEIGHT }}
      onClick={onClick}
      onDoubleClick={onDoubleClick}
      title={row.path}
      role="row"
      aria-selected={selected}
    >
      {row.hasThumb ? <Thumb path={row.path} /> : <Glyph row={row} />}
      <div className="min-w-0 flex-1">
        <div className="truncate leading-tight">{row.name}</div>
        <div className="flex items-center gap-1.5 font-mono text-[10px] opacity-55">
          {row.isDir ? (
            <span>{childCount === undefined ? archiveTag(row.kind) : `${childCount}`}</span>
          ) : (
            <>
              <span className="uppercase">{row.ext}</span>
              <span>{formatBytes(row.size)}</span>
              <span className="truncate">{formatMtime(row.mtimeMs)}</span>
            </>
          )}
        </div>
      </div>
    </div>
  );
}

function archiveTag(kind: string | null): string {
  return kind === "archive" ? "CPK" : "—";
}

function formatMtime(ms: number): string {
  if (!ms) return "—";
  const date = new Date(ms);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

function Thumb({ path }: { path: string }) {
  const [url, setUrl] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    setUrl(null);
    getFileThumbUrlDeferred(path)
      .then((next) => {
        if (alive) setUrl(next);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [path]);

  return (
    <span className="flex size-7 flex-none items-center justify-center overflow-hidden rounded-sm bg-base-content/10">
      {url && <img src={url} alt="" aria-hidden className="size-full object-cover" />}
    </span>
  );
}

function Glyph({ row }: { row: Row }) {
  if (row.isDir) {
    return (
      <svg viewBox="0 0 16 16" className="size-4 flex-none opacity-60" aria-hidden>
        <path
          d="M2 4.5A1.5 1.5 0 0 1 3.5 3h3l1.4 1.5h4.6A1.5 1.5 0 0 1 14 6v5.5A1.5 1.5 0 0 1 12.5 13h-9A1.5 1.5 0 0 1 2 11.5v-7Z"
          fill={row.kind === "archive" ? "currentColor" : "none"}
          stroke="currentColor"
          strokeWidth="1.2"
        />
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 16 16" className="size-4 flex-none opacity-40" aria-hidden>
      <path d="M4 2.5h5l3 3V13a.5.5 0 0 1-.5.5h-7A.5.5 0 0 1 4 13V3a.5.5 0 0 1 .5-.5Z" fill="currentColor" />
    </svg>
  );
}

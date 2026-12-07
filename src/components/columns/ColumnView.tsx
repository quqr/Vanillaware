import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useRef } from "react";

import { t } from "../../i18n";
import { useCompact } from "../../lib/compact";
import { useLibraryStore, COLUMN_WIDTH_DEFAULT } from "../../store/libraryStore";
import { ColumnViewColumn } from "./Column";
import { firstByLetter } from "./model";
import type { IndexedFile } from "../../lib/ipc";

const MIN_WIDTH = 160;
const MAX_WIDTH = 520;
const TYPE_AHEAD_RESET = 700;

export function ColumnView() {
  const columns = useLibraryStore((state) => state.columns);
  const activeColumn = useLibraryStore((state) => state.activeColumn);
  const widths = useLibraryStore((state) => state.columnWidths);
  const filter = useLibraryStore((state) => state.formatFilter);
  const selectRow = useLibraryStore((state) => state.selectRow);
  const enterRow = useLibraryStore((state) => state.enterRow);
  const selectSibling = useLibraryStore((state) => state.selectSibling);
  const setActiveColumn = useLibraryStore((state) => state.setActiveColumn);
  const setColumnWidth = useLibraryStore((state) => state.setColumnWidth);
  const up = useLibraryStore((state) => state.up);
  const unpin = useLibraryStore((state) => state.unpin);
  const scope = useLibraryStore((state) => state.scope);
  const query = useLibraryStore((state) => state.query);
  const compact = useCompact();

  const scroller = useRef<HTMLDivElement | null>(null);
  const typed = useRef({ buffer: "", at: 0, timer: 0 });

  useEffect(() => () => window.clearTimeout(typed.current.timer), []);

  useEffect(() => {
    const node = scroller.current;
    if (!node) return;
    const target = node.querySelector<HTMLElement>(`[data-column="${activeColumn}"]`);
    target?.scrollIntoView({ inline: "nearest", block: "nearest" });
  }, [activeColumn, columns.length]);

  function visibleRows(column: (typeof columns)[number]) {
    return column.entries.filter(
      (row) => row.isDir || filter.length === 0 || filter.includes(row.ext),
    );
  }

  function onKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    const column = columns[activeColumn];
    if (!column) return;

    switch (event.key) {
      case "ArrowDown":
        event.preventDefault();
        selectSibling(1);
        return;
      case "ArrowUp":
        event.preventDefault();
        selectSibling(-1);
        return;
      case "ArrowRight":
        event.preventDefault();
        enterRow(activeColumn);
        return;
      case "ArrowLeft":
        event.preventDefault();
        setActiveColumn(activeColumn - 1);
        return;
      case "Enter":
        event.preventDefault();
        enterRow(activeColumn);
        return;
      case " ":
        event.preventDefault();
        return;
      case "Backspace":
        event.preventDefault();
        void up();
        return;
      case "Escape":
        event.preventDefault();
        unpin();
        return;
      case "Home":
      case "End": {
        const visible = visibleRows(column);
        if (visible.length === 0) return;
        event.preventDefault();
        selectRow(activeColumn, visible[event.key === "Home" ? 0 : visible.length - 1].path);
        return;
      }
      default:
        break;
    }

    if (event.key.length === 1 && /[a-zA-Z0-9]/.test(event.key) && !event.ctrlKey && !event.metaKey) {
      event.preventDefault();
      const now = Date.now();
      const state = typed.current;
      state.buffer = now - state.at > TYPE_AHEAD_RESET ? event.key : `${state.buffer}${event.key}`;
      state.at = now;
      window.clearTimeout(state.timer);
      const buffer = state.buffer;
      state.timer = window.setTimeout(() => {
        const hit = firstByLetter(visibleRows(column), buffer);
        if (hit) selectRow(activeColumn, hit);
      }, TYPE_AHEAD_RESET);
    }
  }

  if (scope === "all" && query.trim().length > 0) {
    return <SearchColumn />;
  }

  if (columns.length === 0) {
    return (
      <div className="flex flex-1 items-center justify-center p-6 text-sm text-base-content/40">
        <span>{t("library.pickRoot")}</span>
      </div>
    );
  }

  const maxWidth = compact ? MIN_WIDTH : MAX_WIDTH;
  const childCountOf = (path: string) => {
    const next = columns[activeColumn + 1];
    return next?.dir === path ? next.entries.length : undefined;
  };

  return (
    <div
      ref={scroller}
      className="flex min-h-0 flex-1 flex-row items-stretch overflow-x-auto outline-none"
      tabIndex={0}
      role="tree"
      aria-label={t("library.mainToolbar")}
      onKeyDown={onKeyDown}
    >
      {columns.map((column, index) => {
        const width = Math.min(widths[index] ?? COLUMN_WIDTH_DEFAULT, maxWidth);
        return (
          <div key={`${column.dir}#${index}`} className="flex h-full flex-row" data-column={index}>
            <ColumnViewColumn
              column={column}
              index={index}
              width={width}
              active={index === activeColumn}
              filter={filter}
              childCountOf={childCountOf}
              onActivate={setActiveColumn}
              onSelect={selectRow}
              onEnter={enterRow}
            />
            <Resizer
              width={width}
              onResize={(next) => setColumnWidth(index, Math.min(Math.max(next, MIN_WIDTH), maxWidth))}
            />
          </div>
        );
      })}
    </div>
  );
}

function SearchColumn() {
  const search = useLibraryStore((state) => state.search);
  const searchPhase = useLibraryStore((state) => state.searchPhase);
  const filter = useLibraryStore((state) => state.formatFilter);
  const open = useLibraryStore((state) => state.open);
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const items = (search?.items ?? []).filter((item) => filter.length === 0 || filter.includes(item.ext));
  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => 44,
    overscan: 12,
  });

  return (
    <section className="flex min-h-0 flex-1 flex-col" aria-label={t("library.searchResults")}>
      <div className="flex h-7 flex-none items-center gap-2 border-b border-base-300 px-2 text-[10px] uppercase tracking-wide text-base-content/50">
        <span className="truncate">{t("library.searchResults")}</span>
        <span className="ml-auto font-mono normal-case">{search?.total ?? "…"}</span>
      </div>
      <div ref={scrollRef} className="min-h-0 flex-1 overflow-y-auto overflow-x-hidden">
        {searchPhase === "loading" && <div className="p-3 font-mono text-[11px] text-base-content/40">...</div>}
        <div className="relative w-full" style={{ height: virtualizer.getTotalSize() }}>
          {virtualizer.getVirtualItems().map((item) => (
            <SearchRow
              key={items[item.index].path}
              item={items[item.index]}
              top={item.start}
              onOpen={() => open(items[item.index].path)}
            />
          ))}
        </div>
        {search?.truncated && (
          <div className="p-2 font-mono text-[10px] text-base-content/50">{t("common.truncated")}</div>
        )}
      </div>
    </section>
  );
}

function SearchRow({ item, top, onOpen }: { item: IndexedFile; top: number; onOpen(): void }) {
  const cut = Math.max(item.path.lastIndexOf("\\"), item.path.lastIndexOf("/"));
  const dir = item.path.slice(0, cut);
  return (
    <button
      type="button"
      className="absolute left-0 flex w-full cursor-default select-none flex-col items-start gap-0.5 overflow-hidden px-3 text-left hover:bg-base-content/5"
      style={{ top, height: 44 }}
      onClick={onOpen}
      title={item.path}
    >
      <span className="w-full truncate text-[12px]">{item.name}</span>
      <span className="w-full truncate font-mono text-[10px] text-base-content/50">
        <span className="uppercase">{item.ext}</span> · {dir}
      </span>
    </button>
  );
}

function Resizer({
  width,
  onResize,
}: {
  width: number;
  onResize(next: number): void;
}) {
  const origin = useRef({ x: 0, width: 0 });
  return (
    <div
      className="w-[3px] flex-none cursor-col-resize bg-base-300/40 transition-colors hover:bg-primary/50"
      role="separator"
      aria-orientation="vertical"
      aria-label={`${width}`}
      onPointerDown={(event) => {
        origin.current = { x: event.clientX, width };
        event.currentTarget.setPointerCapture(event.pointerId);
      }}
      onPointerMove={(event) => {
        if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
        onResize(origin.current.width + (event.clientX - origin.current.x));
      }}
      onPointerUp={(event) => event.currentTarget.releasePointerCapture(event.pointerId)}
    />
  );
}

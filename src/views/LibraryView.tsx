import { useEffect } from "react";

import { useLibraryStore } from "../store/libraryStore";
import { PROFILE_PRESETS, useAppStore } from "../store/appStore";
import { useCompact } from "../lib/compact";
import { api } from "../lib/ipc";
import { Toolbar } from "../components/library/Toolbar";
import { ViewerPanel } from "../components/library/ViewerPanel";
import { ColumnView } from "../components/columns/ColumnView";

export function LibraryView() {
  const root = useLibraryStore((s) => s.root);
  const rootIsArchive = useLibraryStore((s) => s.rootIsArchive);
  const loadFormats = useLibraryStore((s) => s.loadFormats);
  const openedPath = useLibraryStore((s) => s.openedPath);
  const profileMode = useAppStore((s) => s.profileMode);
  const setProfile = useAppStore((s) => s.setProfile);
  const layoutMode = useAppStore((s) => s.layoutMode);
  const setLayoutMode = useAppStore((s) => s.setLayoutMode);
  const viewerWidth = useAppStore((s) => s.viewerWidth);
  const setViewerWidth = useAppStore((s) => s.setViewerWidth);
  const compact = useCompact();

  useEffect(() => {
    void loadFormats();
  }, [loadFormats]);

  useEffect(() => {
    if (!root || rootIsArchive) return;
    let alive = true;

    if (profileMode === "auto") {
      void api
        .detectProfile(root)
        .then((profile) => {
          if (alive) setProfile(profile);
        })
        .catch(() => undefined);
    } else {
      setProfile(PROFILE_PRESETS[profileMode]);
    }

    return () => {
      alive = false;
    };
  }, [root, rootIsArchive, profileMode, setProfile]);

  const adaptiveWidth = openedPath ? (compact ? 420 : 620) : 0;
  const panelWidth = layoutMode === "manual" ? Math.min(viewerWidth, compact ? 420 : 900) : adaptiveWidth;

  return (
    <div className="flex h-full flex-col">
      <Toolbar
        layoutMode={layoutMode}
        onToggleLayout={() => setLayoutMode(layoutMode === "adaptive" ? "manual" : "adaptive")}
      />

      <div className="flex min-h-0 flex-1 flex-row">
        <ColumnView />

        {panelWidth > 0 && (
          <Divider
            width={panelWidth}
            onDelta={(dx) => setViewerWidth(panelWidth - dx)}
          />
        )}

        {panelWidth > 0 && (
          <aside
            className="flex min-h-0 flex-none flex-col overflow-hidden border-l border-base-300 bg-base-200"
            style={{ width: panelWidth }}
          >
            <ViewerPanel />
          </aside>
        )}
      </div>
    </div>
  );
}

function Divider({ width, onDelta }: { width: number; onDelta: (dx: number) => void }) {
  return (
    <div
      className="w-1 flex-none cursor-col-resize bg-transparent transition-colors hover:bg-primary/40"
      role="separator"
      aria-orientation="vertical"
      aria-label={`${width}`}
      onPointerDown={(event) => {
        event.currentTarget.setPointerCapture(event.pointerId);
      }}
      onPointerMove={(event) => {
        if (event.currentTarget.hasPointerCapture(event.pointerId)) onDelta(event.movementX);
      }}
      onPointerUp={(event) => {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }}
    />
  );
}

import { t } from "../../../i18n";
import { layerKey, layerVisible, quadPoints, type LayerFilter } from "../../../lib/sceneDraw";
import type { Scene, SceneLayer } from "../../../lib/ipc";
import type { Hud } from "./hooks";

export type { Hud };

/** UVs for the untextured quads: the 1x1 white texture, tinted to the layer colour. */
export const FLAT_UVS = new Float32Array([0, 0, 1, 0, 1, 1, 0, 1]);

export function positionsOf(quad: number[], matrix: number[]): Float32Array {
  const out = new Float32Array(8);
  const points = quadPoints(quad, matrix);
  for (let index = 0; index < points.length; index += 1) {
    out[index * 2] = points[index][0];
    out[index * 2 + 1] = points[index][1];
  }
  return out;
}

export function Transport({
  scene,
  skeletonIndex,
  selectSkeleton,
  playing,
  togglePlay,
  seek,
  speed,
  setSpeed,
  hud,
  loopId,
}: {
  scene: Scene;
  skeletonIndex: number;
  selectSkeleton: (index: number) => void;
  playing: boolean;
  togglePlay: () => void;
  seek: (frame: number) => void;
  speed: number;
  setSpeed: (value: number) => void;
  hud: Hud;
  loopId: number;
}) {
  const total = hud.frames;
  return (
    <div className="flex flex-none items-center gap-1.5 border-b border-base-300 bg-base-200 px-2 py-1.5">
      <select
        className="select select-xs"
        value={skeletonIndex}
        onChange={(event) => selectSkeleton(Number(event.target.value))}
        title={t("scene.skeletonGroup", { count: scene.skeletons.length })}
      >
        {scene.skeletons.map((item, index) => (
          <option key={index} value={index}>
            {item.name || t("scene.skeletonName", { index })} · {t("scene.bones", { count: item.bones.length })}
          </option>
        ))}
      </select>

      <button className="btn btn-xs" onClick={togglePlay} disabled={total === 0}>
        {playing ? t("common.pause") : t("common.play")}
      </button>
      <button className="btn btn-xs" onClick={() => seek(hud.frame - 1)} title={t("video.prevFrame")}>
        ◀
      </button>
      <button
        className="btn btn-xs"
        onClick={() => seek(Math.min(total - 1, hud.frame + 1))}
        title={t("video.nextFrame")}
      >
        ▶
      </button>

      <select
        className="select select-xs"
        value={speed}
        onChange={(event) => setSpeed(Number(event.target.value))}
        title={t("scene.speed")}
      >
        {[0.25, 0.5, 1, 2, 4].map((value) => (
          <option key={value} value={value}>
            {value}×
          </option>
        ))}
      </select>

      <div className="flex-1" />
      <span className="font-mono text-[11px] text-base-content/60">
        {t("scene.hud", { frame: hud.frame + 1, total, time: hud.time, bones: hud.bones, loop: loopId })}
      </span>
    </div>
  );
}

export function CanvasStage({
  wrapRef,
  zoomLabel,
  hud,
  textureError,
}: {
  wrapRef: React.RefObject<HTMLDivElement | null>;
  zoomLabel: number;
  hud: Hud;
  textureError: string | null;
}) {
  return (
    <div
      className="relative min-h-0 flex-1 cursor-grab overflow-hidden bg-base-200 active:cursor-grabbing"
      ref={wrapRef}
      style={{
        backgroundImage:
          "repeating-conic-gradient(color-mix(in oklab, currentColor 12%, transparent) 0% 25%, transparent 0% 50%)",
        backgroundSize: "16px 16px",
      }}
    >
      <div className="pointer-events-none absolute left-2 top-2 flex gap-1.5">
        <span className="badge badge-sm bg-base-100/90">{Math.round(zoomLabel * 100)}%</span>
        <span className="badge badge-sm bg-base-100/90">{hud.layerCount} layers</span>
        {hud.attach && (
          <span className="badge badge-sm badge-success">
            {hud.attach.kind} {hud.attach.id}
          </span>
        )}
        {textureError && (
          <span className="badge badge-sm badge-error" title={textureError}>
            {t("scene.textureFailed")}
          </span>
        )}
      </div>
    </div>
  );
}

export function Timeline({
  total,
  loopId,
  frame,
  seek,
}: {
  total: number;
  loopId: number;
  frame: number;
  seek: (frame: number) => void;
}) {
  return (
    <div className="flex flex-none flex-col gap-1.5 border-t border-base-300 bg-base-200 px-2 py-1.5">
      <div
        className="relative h-6 cursor-pointer border border-base-300 bg-base-100"
        onPointerDown={(event) => {
          const rect = event.currentTarget.getBoundingClientRect();
          const ratio = Math.min(0.999, Math.max(0, (event.clientX - rect.left) / rect.width));
          seek(Math.floor(ratio * total));
        }}
      >
        {total > 0 &&
          total <= 240 &&
          Array.from({ length: total }, (_, index) => (
            <div
              key={index}
              className="absolute inset-y-0 w-px bg-base-300"
              style={{ left: `${(index / total) * 100}%` }}
            />
          ))}
        {loopId >= 0 && total > 0 && (
          <div
            className="absolute inset-y-0 w-px bg-warning"
            style={{ left: `${(loopId / total) * 100}%` }}
            title={t("scene.loopStart")}
          />
        )}
        <div
          className="absolute -top-0.5 -bottom-0.5 w-0.5 bg-primary shadow-md"
          style={{ left: `${total > 0 ? (frame / total) * 100 : 0}%` }}
        />
      </div>
    </div>
  );
}

export function LayerPanel({
  currentLayers,
  filter,
  toggleLayer,
  showHitbox,
  setShowHitbox,
  showOutline,
  setShowOutline,
  applyTint,
  setApplyTint,
  attributeBits,
  hiddenLayers,
  attributeMask,
  toggleAttribute,
  showEverything,
}: {
  currentLayers: SceneLayer[];
  filter: LayerFilter;
  toggleLayer: (key: string) => void;
  showHitbox: boolean;
  setShowHitbox: (value: boolean) => void;
  showOutline: boolean;
  setShowOutline: (value: boolean) => void;
  applyTint: boolean;
  setApplyTint: (value: boolean) => void;
  attributeBits: [string, number][];
  hiddenLayers: Set<string>;
  attributeMask: Set<string>;
  toggleAttribute: (bit: string) => void;
  showEverything: () => void;
}) {
  return (
    <details className="collapse collapse-arrow shrink-0 border-t border-base-300 bg-base-200">
      <summary className="collapse-title font-mono text-xs text-base-content/60">
        {t("scene.layers", { count: currentLayers.length })}
      </summary>
      <div className="collapse-content">
        {currentLayers.length === 0 && (
          <div className="font-mono text-xs text-base-content/50">{t("scene.noLayers")}</div>
        )}
        <div className="max-h-56 overflow-y-auto">
          {currentLayers.map((layer, index) => (
            <LayerRow key={index} index={index} layer={layer} filter={filter} onToggle={toggleLayer} />
          ))}
        </div>

        <div className="mt-1 font-mono text-[10px] leading-tight text-base-content/40">
          {t("scene.layerHint")}
        </div>
        <div className="mt-2 border-t border-base-300 pt-1.5">
          <ToggleRow label={t("scene.hitbox")} checked={showHitbox} onChange={setShowHitbox} />
          <ToggleRow label={t("scene.outline")} checked={showOutline} onChange={setShowOutline} />
          <ToggleRow label={t("scene.tint")} checked={applyTint} onChange={setApplyTint} />
        </div>

        <div className="mt-1 border-t border-base-300 pt-1.5">
          <div className="flex items-center justify-between gap-2">
            <span className="font-mono text-[11px] text-base-content/60">
              {t("scene.attributes", { count: attributeBits.length })}
            </span>
            {(hiddenLayers.size > 0 || attributeMask.size > 0) && (
              <button className="btn btn-ghost btn-xs" onClick={showEverything}>
                {t("scene.showEverything")}
              </button>
            )}
          </div>
          {attributeBits.length === 0 ? (
            <div className="font-mono text-[11px] text-base-content/40">{t("scene.noAttributes")}</div>
          ) : (
            attributeBits.map(([bit, count]) => (
              <label
                key={bit}
                className="flex cursor-pointer items-center gap-1.5 py-0.5 font-mono text-[11px]"
                title={t("scene.attributeHint")}
              >
                <input
                  type="checkbox"
                  className="checkbox checkbox-xs"
                  checked={attributeMask.has(bit)}
                  onChange={() => toggleAttribute(bit)}
                />
                <span className={attributeMask.has(bit) ? "text-base-content" : "text-base-content/60"}>
                  {bit} · {count}
                </span>
              </label>
            ))
          )}
        </div>
      </div>
    </details>
  );
}

function LayerRow({
  index,
  layer,
  filter,
  onToggle,
}: {
  index: number;
  layer: SceneLayer;
  filter: LayerFilter;
  onToggle: (key: string) => void;
}) {
  const fog = layer.fog?.[0] ?? null;
  const key = layerKey(layer);
  const visible = layerVisible(layer, filter);
  const bits = layer.attribute?.join(" ") ?? null;
  const detail = [
    `tex ${layer.texId ?? "-"}`,
    `b${layer.blendId}`,
    layer.flags,
    bits,
    layer.colorize,
  ]
    .filter(Boolean)
    .join(" · ");
  return (
    <div
      className={`flex items-center gap-1.5 border-b border-base-300 px-1 py-0.5 font-mono text-[11px] text-base-content/80 ${
        visible ? "" : "opacity-40"
      }`}
    >
      <input
        type="checkbox"
        className="checkbox checkbox-xs shrink-0"
        checked={!filter.hidden.has(key)}
        onChange={() => onToggle(key)}
        title={visible ? t("scene.hideLayer") : t("scene.showLayer")}
      />
      <span className="size-2 shrink-0 border border-base-300" style={{ background: fog ?? "transparent" }} />
      <span className="w-6 shrink-0 text-base-content/50">{index}</span>
      <span className="min-w-0 truncate" title={detail}>
        {detail}
      </span>
    </div>
  );
}

function ToggleRow({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <label className="flex cursor-pointer items-center gap-1.5 py-0.5 font-mono text-[11px]">
      <input
        type="checkbox"
        className="toggle toggle-xs"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span className={checked ? "" : "text-base-content/50"}>{label}</span>
    </label>
  );
}

import type { SceneAnimation, SceneAttach, SceneLayer } from "../ipc";
import {
  boneAnimation,
  quadCorners,
  quadPoints,
  type BoneHitbox,
  type BoneLayer,
  type Point,
} from "./anim";

export interface Camera {
  zoom: number;
  panX: number;
  panY: number;
}


/**
 * What the layer list lets the viewer switch off. `hidden` holds the keys of
 * layers the viewer turned off by hand, `attributes` the `s4.attrib` bits that
 * are treated as present on the object.
 */
export interface LayerFilter {
  hidden: ReadonlySet<string>;
  attributes: ReadonlySet<string>;
}

export const NO_FILTER: LayerFilter = { hidden: new Set(), attributes: new Set() };

/**
 * Stable identity for one `s4` record. The same keyframe is reached from every
 * bone that plays it and the resolved list is rebuilt on each frame, so the
 * toggle cannot key on the row position; the record's own content is stable.
 */
export function layerKey(layer: SceneLayer): string {
  const shape = layer.dst.slice(2, 10).join(",");
  return `${layer.flags}|${layer.blendId}|${layer.texId ?? "-"}|${shape}`;
}

/**
 * `s4.attrib` is the object-level mask the engine tests with
 * `(object_mask & part_mask) != 0 -> skip` (`f_70005914d0`). The preview has no
 * character customisation record, so the viewer supplies the object mask: a
 * ticked bit hides every layer that carries it. An empty mask keeps everything,
 * i.e. "no customisation" — 34% of the corpus layers carry at least one bit.
 */
export function layerVisible(layer: SceneLayer, filter: LayerFilter): boolean {
  if (filter.hidden.has(layerKey(layer))) return false;
  if (filter.attributes.size === 0 || !layer.attribute) return true;
  for (const bit of layer.attribute) {
    if (filter.attributes.has(bit)) return false;
  }
  return true;
}


export function boundsOf(
  layers: BoneLayer[],
  hitboxes: BoneHitbox[],
): [Point, Point] | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  const add = ([x, y]: Point) => {
    minX = Math.min(minX, x);
    minY = Math.min(minY, y);
    maxX = Math.max(maxX, x);
    maxY = Math.max(maxY, y);
  };
  for (const item of layers) for (const point of quadPoints(item.layer.dst, item.matrix)) add(point);
  for (const item of hitboxes) for (const point of quadPoints(item.quad, item.matrix)) add(point);
  if (!Number.isFinite(minX)) return null;
  return [
    [minX, minY],
    [maxX, maxY],
  ];
}

export function srcUvs(src: number[] | null, width: number, height: number): Float32Array {
  const out = new Float32Array(8);
  const values = src ? quadCorners(src) : [];
  let normalized = true;
  for (let i = 0; i < 8; i += 1) {
    if ((values[i] ?? 0) > 1) normalized = false;
  }
  for (let i = 0; i < 8; i += 1) {
    const value = values[i] ?? 0;
    out[i] = normalized ? value : i % 2 === 0 ? value / width : value / height;
  }
  return out;
}

export function fitCamera(
  [[minX, minY], [maxX, maxY]]: [Point, Point],
  width: number,
  height: number,
): Camera {
  const boxWidth = Math.max(1, maxX - minX);
  const boxHeight = Math.max(1, maxY - minY);
  const zoom = Math.min((width * 0.9) / boxWidth, (height * 0.9) / boxHeight, 4);
  const centerX = (minX + maxX) / 2;
  const centerY = (minY + maxY) / 2;
  return { zoom, panX: -centerX * zoom, panY: -centerY * zoom };
}

export function skeletonLength(
  bones: SceneAttach[],
  animations: Map<number, SceneAnimation>,
): number {
  let longest = 0;
  for (const bone of bones) {
    const animation = boneAnimation(animations, bone);
    if (animation) longest = Math.max(longest, animation.frames.length);
  }
  return longest;
}

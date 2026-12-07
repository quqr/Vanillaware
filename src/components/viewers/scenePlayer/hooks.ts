import { useCallback, useEffect, useRef } from "react";
import { Texture } from "pixi.js";
import { api, type Scene, type SceneAttach } from "../../../lib/ipc";
import { t } from "../../../i18n";
import { textureFromPng, type PixiRenderer } from "../../../lib/pixiScene";
import { newBoneStates, type BoneState } from "../../../lib/sceneDraw";

export interface Playhead {
  skeletonIndex: number;
  bones: BoneState[];
  playing: boolean;
  speed: number;
  dirty: boolean;
}

export interface Hud {
  frame: number;
  frames: number;
  bones: number;
  layerCount: number;
  time: number;
  attach: SceneAttach | null;
}

export function newPlayhead(boneCount: number): Playhead {
  return {
    skeletonIndex: 0,
    bones: newBoneStates(boneCount),
    playing: true,
    speed: 1,
    dirty: true,
  };
}

/**
 * Owns the texture cache for one scene: lazily fetches atlas PNGs through the
 * backend, keeps an in-flight set so concurrent layers share one request, and
 * reports the first failure as a non-fatal banner.
 */
export function useTextureLoader(
  scene: Scene | null,
  playheadRef: React.RefObject<Playhead>,
  setTextureError: React.Dispatch<React.SetStateAction<string | null>>,
) {
  const texturesRef = useRef(new Map<number, Texture>());
  const inflightTexRef = useRef(new Map<number, Promise<void>>());

  const ensureTextureAsync = useCallback(
    (mbsPath: string, texId: number): Promise<void> => {
      if (texturesRef.current.has(texId)) return Promise.resolve();

      const running = inflightTexRef.current.get(texId);
      if (running) return running;

      const task = api
        .getAtlasPng(mbsPath, texId)
        .then(textureFromPng)
        .then((texture) => {
          texturesRef.current.set(texId, texture);
          if (playheadRef.current) playheadRef.current.dirty = true;
        })
        .catch((error: unknown) => {
          setTextureError((previous) => previous ?? t("scene.textureLoad", { texId, error: String(error) }));
        })
        .finally(() => inflightTexRef.current.delete(texId));

      inflightTexRef.current.set(texId, task);
      return task;
    },
    [playheadRef, setTextureError],
  );

  const ensureTexture = useCallback(
    (mbsPath: string, texId: number) => {
      void ensureTextureAsync(mbsPath, texId);
    },
    [ensureTextureAsync],
  );

  useEffect(() => {
    if (!scene) return;
    let cancelled = false;

    const referenced = new Set<number>();
    for (const keyframe of scene.keyframe) {
      for (const layer of keyframe?.layers ?? []) {
        if (layer?.texId !== null && layer?.texId !== undefined) referenced.add(layer.texId);
      }
    }
    const ids = referenced.size > 0 ? [...referenced] : scene.atlas.map((frame) => frame.texId);
    void (async () => {
      for (const texId of ids) {
        if (cancelled) return;
        await ensureTextureAsync(scene.mbsPath, texId);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [scene, ensureTextureAsync]);

  const disposeTextures = useCallback(() => {
    for (const texture of texturesRef.current.values()) texture.destroy(true);
    texturesRef.current.clear();
    inflightTexRef.current.clear();
  }, []);

  return { texturesRef, ensureTexture, disposeTextures };
}

/** Wheel-zoom and pointer-pan wiring for the scene canvas. Returns a detach fn. */
export function attachCanvasControls(
  canvas: HTMLCanvasElement,
  renderer: PixiRenderer,
  onZoom: (zoom: number) => void,
): () => void {
  const onWheel = (event: WheelEvent) => {
    event.preventDefault();
    renderer.zoomAt(event.deltaY < 0 ? 1.12 : 1 / 1.12);
    onZoom(renderer.getCamera().zoom);
  };
  let lastX = 0;
  let lastY = 0;
  let dragging = false;
  const onDown = (event: PointerEvent) => {
    dragging = true;
    lastX = event.clientX;
    lastY = event.clientY;
    canvas.dataset.panning = "true";
    canvas.setPointerCapture(event.pointerId);
  };
  const onMove = (event: PointerEvent) => {
    if (!dragging) return;
    renderer.panBy(event.clientX - lastX, event.clientY - lastY);
    lastX = event.clientX;
    lastY = event.clientY;
  };
  const onUp = () => {
    dragging = false;
    canvas.dataset.panning = "false";
  };
  canvas.addEventListener("wheel", onWheel, { passive: false });
  canvas.addEventListener("pointerdown", onDown);
  canvas.addEventListener("pointermove", onMove);
  canvas.addEventListener("pointerup", onUp);
  canvas.addEventListener("pointercancel", onUp);

  return () => {
    canvas.removeEventListener("wheel", onWheel);
    canvas.removeEventListener("pointerdown", onDown);
    canvas.removeEventListener("pointermove", onMove);
    canvas.removeEventListener("pointerup", onUp);
    canvas.removeEventListener("pointercancel", onUp);
  };
}

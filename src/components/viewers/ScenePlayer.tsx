import { t } from "../../i18n";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Texture } from "pixi.js";
import { api, type Scene, type SceneAnimation, type SceneAttach } from "../../lib/ipc";
import {
  NO_TINT,
  PixiRenderer,
  multiplyTint,
  parseColor,
  type RenderFrame,
  type RenderLayer,
  type Tint,
} from "../../lib/pixiScene";
import {
  animationIndex,
  boneAnimation,
  boundsOf,
  fitCamera,
  layerVisible,
  newBoneStates,
  NO_FILTER,
  resolveBones,
  skeletonLength,
  srcUvs,
  stepBone,
  type LayerFilter,
} from "../../lib/sceneDraw";
import { CanvasStage, FLAT_UVS, LayerPanel, positionsOf, Timeline, Transport } from "./scenePlayer/parts";
import { attachCanvasControls, newPlayhead, useTextureLoader, type Hud, type Playhead } from "./scenePlayer/hooks";

export function ScenePlayer({ path, tag }: { path: string; tag: string }) {
  const [scene, setScene] = useState<Scene | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [textureError, setTextureError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const [skeletonIndex, setSkeletonIndex] = useState(0);
  const [playing, setPlaying] = useState(true);
  const [speed, setSpeed] = useState(1);
  const [showHitbox, setShowHitbox] = useState(false);
  const [showOutline, setShowOutline] = useState(false);
  const [applyTint, setApplyTint] = useState(true);
  const [hiddenLayers, setHiddenLayers] = useState<Set<string>>(new Set());
  const [attributeMask, setAttributeMask] = useState<Set<string>>(new Set());
  const [hud, setHud] = useState<Hud>({
    frame: 0,
    frames: 0,
    bones: 0,
    layerCount: 0,
    time: 0,
    attach: null,
  });
  const [zoomLabel, setZoomLabel] = useState(1);

  const wrapRef = useRef<HTMLDivElement>(null);
  const rendererRef = useRef<PixiRenderer | null>(null);
  const sceneRef = useRef<Scene | null>(null);
  const animationsRef = useRef<Map<number, SceneAnimation>>(new Map());
  const playheadRef = useRef<Playhead>(newPlayhead(0));
  const optionsRef = useRef({
    showHitbox: false,
    showOutline: false,
    applyTint: true,
    filter: NO_FILTER as LayerFilter,
  });
  const hudAtRef = useRef(0);

  const { texturesRef, ensureTexture, disposeTextures } = useTextureLoader(scene, playheadRef, setTextureError);

  const attributeBits = useMemo(() => {
    const counts = new Map<string, number>();
    for (const keyframe of scene?.keyframe ?? []) {
      for (const layer of keyframe?.layers ?? []) {
        for (const bit of layer?.attribute ?? []) counts.set(bit, (counts.get(bit) ?? 0) + 1);
      }
    }
    return [...counts.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  }, [scene]);

  const filter = useMemo<LayerFilter>(
    () => ({ hidden: hiddenLayers, attributes: attributeMask }),
    [hiddenLayers, attributeMask],
  );

  useEffect(() => {
    playheadRef.current.playing = playing;
    playheadRef.current.speed = speed;
  }, [playing, speed]);

  useEffect(() => {
    optionsRef.current = { showHitbox, showOutline, applyTint, filter };
    playheadRef.current.dirty = true;
  }, [showHitbox, showOutline, applyTint, filter]);

  useEffect(() => {
    if (!path) {
      setScene(null);
      sceneRef.current = null;
      return;
    }

    let alive = true;
    setLoading(true);
    setError(null);
    setTextureError(null);
    setSkeletonIndex(0);
    setHiddenLayers(new Set());
    setAttributeMask(new Set());

    api
      .previewScene(path, tag)
      .then((next) => {
        if (!alive) return;
        sceneRef.current = next;
        animationsRef.current = animationIndex(next);
        const first = next.skeletons[0];
        playheadRef.current = newPlayhead(first?.bones.length ?? 0);
        setScene(next);
        setPlaying(true);
        setHud({
          frame: 0,
          frames: skeletonLength(first?.bones ?? [], animationsRef.current),
          bones: first?.bones.length ?? 0,
          layerCount: 0,
          time: 0,
          attach: null,
        });
      })
      .catch((e) => {
        if (alive) setError(String(e));
      })
      .finally(() => {
        if (alive) setLoading(false);
      });

    return () => {
      alive = false;
    };
  }, [path, tag]);

  const bonesOf = useCallback((index: number): SceneAttach[] => {
    return sceneRef.current?.skeletons[index]?.bones ?? [];
  }, []);

  const drawFrame = useCallback(() => {
    const renderer = rendererRef.current;
    const scene = sceneRef.current;
    if (!renderer || !scene) return;

    const playhead = playheadRef.current;
    const animations = animationsRef.current;
    const bones = scene.skeletons[playhead.skeletonIndex]?.bones ?? [];
    const resolved = resolveBones(scene, bones, playhead.bones, animations);
    const filter = optionsRef.current.filter;

    const renderLayers: RenderLayer[] = [];
    for (const item of resolved.layers) {
      const layer = item.layer;
      if (!layerVisible(layer, filter)) continue;
      // `s4.flags & 4` drops the texture binding but the layer is still
      // submitted (`0x700057e238` jumps straight to the colour path), so it is
      // a solid quad filled with the layer colour, not a hidden layer.
      const flat = layer.texId === null;
      const texture = flat ? Texture.WHITE : texturesRef.current.get(layer.texId ?? -1);
      if (!texture) {
        ensureTexture(scene.mbsPath, layer.texId as number);
        continue;
      }
      if (!flat && layer.src === null) continue;
      const frameTint = optionsRef.current.applyTint ? parseColor(item.color) : NO_TINT;
      const tint: Tint = layer.fog?.[0] ? multiplyTint(frameTint, parseColor(layer.fog[0])) : frameTint;
      renderLayers.push({
        positions: positionsOf(layer.dst, item.matrix),
        uvs: flat ? FLAT_UVS : srcUvs(layer.src as number[], texture.width, texture.height),
        texture,
        tint: tint.tint,
        alpha: tint.alpha,
        blendId: layer.blendId,
        colorId: layer.colorId > 0 ? layer.colorId : null,
      });
    }

    const hitboxQuads = resolved.hitboxes.map((item) => positionsOf(item.quad, item.matrix));
    const input: RenderFrame = { layers: renderLayers, hitboxes: hitboxQuads };
    renderer.submit(input, optionsRef.current);

    const now = performance.now();
    if (now - hudAtRef.current > 100) {
      hudAtRef.current = now;
      let frame = 0;
      let frames = 0;
      let time = 0;
      let attach: SceneAttach | null = null;
      for (let index = 0; index < bones.length; index += 1) {
        const animation = boneAnimation(animations, bones[index]);
        if (!animation) continue;
        const at = Math.min(playhead.bones[index]?.frameIndex ?? 0, animation.frames.length - 1);
        if (at >= frame) {
          frame = at;
          time = animation.frames[at]?.time ?? 0;
          attach = animation.frames[at]?.attach ?? null;
        }
        frames = Math.max(frames, animation.frames.length);
      }
      setHud({ frame, frames, bones: bones.length, layerCount: renderLayers.length, time, attach });
    }
  }, [ensureTexture]);

  const fitScene = useCallback(() => {
    const renderer = rendererRef.current;
    const scene = sceneRef.current;
    const wrap = wrapRef.current;
    if (!renderer || !scene || !wrap) return;

    const bones = scene.skeletons[0]?.bones ?? [];
    const animations = animationsRef.current;
    const probes = newBoneStates(bones.length);
    let bounds: ReturnType<typeof boundsOf> = null;
    for (let frame = 0; frame < 60 && !bounds; frame += 1) {
      for (const probe of probes) probe.frameIndex = frame;
      const resolved = resolveBones(scene, bones, probes, animations);
      bounds = boundsOf(resolved.layers, resolved.hitboxes);
    }
    if (bounds) renderer.setCamera(fitCamera(bounds, wrap.clientWidth, wrap.clientHeight));
    setZoomLabel(renderer.getCamera().zoom);
  }, []);

  const hasScene = scene !== null;
  useEffect(() => {
    if (!hasScene) return;
    const wrap = wrapRef.current;
    if (!wrap) return;

    let disposed = false;
    let created: PixiRenderer | null = null;
    let detach: () => void = () => undefined;

    const onTick = (deltaMs: number) => {
      const playhead = playheadRef.current;
      const scene = sceneRef.current;
      if (!scene) return;
      const bones = scene.skeletons[playhead.skeletonIndex]?.bones ?? [];
      let changed = playhead.dirty;

      if (playhead.playing && bones.length > 0) {
        let running = 0;
        for (let index = 0; index < bones.length; index += 1) {
          const animation = boneAnimation(animationsRef.current, bones[index]);
          const state = playhead.bones[index];
          if (!animation || !state) continue;
          if (stepBone(animation, state, deltaMs, playhead.speed)) changed = true;
          if (!state.done) running += 1;
        }
        if (running === 0) {
          playhead.playing = false;
          setPlaying(false);
        }
      }

      if (!changed) return;
      playhead.dirty = false;
      drawFrame();
    };

    PixiRenderer.create(wrap, wrap.clientWidth, wrap.clientHeight, onTick)
      .then((renderer) => {
        if (disposed) {
          renderer.destroy();
          return;
        }
        created = renderer;
        rendererRef.current = renderer;
        detach = attachCanvasControls(renderer.canvas, renderer, setZoomLabel);

        if (sceneRef.current) fitScene();
        else setZoomLabel(renderer.getCamera().zoom);

        playheadRef.current.dirty = true;
        drawFrame();
      })
      .catch((e) => setError(String(e)));

    return () => {
      disposed = true;
      rendererRef.current = null;
      detach();
      created?.destroy();
    };
  }, [drawFrame, fitScene, hasScene]);

  useEffect(() => {
    const wrap = wrapRef.current;
    if (!wrap) return;
    const observer = new ResizeObserver(([entry]) => {
      const renderer = rendererRef.current;
      if (!renderer) return;
      renderer.resize(entry.contentRect.width, entry.contentRect.height);
      playheadRef.current.dirty = true;
    });
    observer.observe(wrap);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (!scene) return;
    fitScene();
    playheadRef.current.dirty = true;

    return () => {
      disposeTextures();
    };
  }, [scene, fitScene, disposeTextures]);

  function selectSkeleton(index: number) {
    const playhead = playheadRef.current;
    playhead.skeletonIndex = index;
    playhead.bones = newBoneStates(bonesOf(index).length);
    playhead.playing = false;
    playhead.dirty = true;
    setSkeletonIndex(index);
    setPlaying(false);
    setHud((prev) => ({ ...prev, frame: 0, time: 0, attach: null }));
  }

  function seek(frame: number) {
    const playhead = playheadRef.current;
    const bones = bonesOf(playhead.skeletonIndex);
    for (let index = 0; index < bones.length; index += 1) {
      const animation = boneAnimation(animationsRef.current, bones[index]);
      const state = playhead.bones[index];
      if (!animation || !state) continue;
      state.frameIndex = Math.max(0, Math.min(frame, animation.frames.length - 1));
      state.remaining = -1;
      state.done = false;
    }
    playhead.playing = false;
    playhead.dirty = true;
    setPlaying(false);
  }

  function togglePlay() {
    const playhead = playheadRef.current;
    playhead.playing = !playhead.playing;
    if (playhead.playing) {
      for (const state of playhead.bones) {
        state.done = false;
        state.remaining = -1;
      }
    }
    setPlaying(playhead.playing);
  }

  function toggleLayer(key: string) {
    setHiddenLayers((previous) => {
      const next = new Set(previous);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  }

  function toggleAttribute(bit: string) {
    setAttributeMask((previous) => {
      const next = new Set(previous);
      if (next.has(bit)) next.delete(bit);
      else next.add(bit);
      return next;
    });
  }

  function showEverything() {
    setHiddenLayers(new Set());
    setAttributeMask(new Set());
  }

  if (!path) {
    return (
      <div className="flex flex-1 items-center justify-center p-4 font-mono text-sm text-base-content/50">
        {t("scene.pickMbs")}
      </div>
    );
  }

  if (loading && !scene) {
    return (
      <div className="flex flex-1 items-center justify-center p-4 font-mono text-sm text-base-content/50">
        {t("scene.parsing")}
      </div>
    );
  }

  if (error) {
    return <div className="flex flex-1 items-center justify-center p-4 text-sm text-error">{error}</div>;
  }

  if (!scene)
    return (
      <div className="flex flex-1 items-center justify-center p-4 font-mono text-sm text-base-content/50">{t("common.empty")}</div>
    );

  const currentLayers = resolveBones(
    scene,
    scene.skeletons[skeletonIndex]?.bones ?? [],
    playheadRef.current.bones,
    animationsRef.current,
  ).layers.map((item) => item.layer);

  const loopId = (() => {
    for (const bone of scene.skeletons[skeletonIndex]?.bones ?? []) {
      const animation = boneAnimation(animationsRef.current, bone);
      if (animation) return animation.loopId;
    }
    return -1;
  })();

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      <Transport
        scene={scene}
        skeletonIndex={skeletonIndex}
        selectSkeleton={selectSkeleton}
        playing={playing}
        togglePlay={togglePlay}
        seek={seek}
        speed={speed}
        setSpeed={setSpeed}
        hud={hud}
        loopId={loopId}
      />
      <CanvasStage wrapRef={wrapRef} zoomLabel={zoomLabel} hud={hud} textureError={textureError} />
      <Timeline total={hud.frames} loopId={loopId} frame={hud.frame} seek={seek} />
      <LayerPanel
        currentLayers={currentLayers}
        filter={filter}
        toggleLayer={toggleLayer}
        showHitbox={showHitbox}
        setShowHitbox={setShowHitbox}
        showOutline={showOutline}
        setShowOutline={setShowOutline}
        applyTint={applyTint}
        setApplyTint={setApplyTint}
        attributeBits={attributeBits}
        hiddenLayers={hiddenLayers}
        attributeMask={attributeMask}
        toggleAttribute={toggleAttribute}
        showEverything={showEverything}
      />
    </div>
  );
}

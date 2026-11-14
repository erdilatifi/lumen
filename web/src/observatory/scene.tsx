import { Canvas, useFrame } from "@react-three/fiber";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import * as THREE from "three";
import { formatMs } from "@/lib/utils";
import { Controls } from "./camera";
import { AdaptiveQuality, Bloom } from "./effects";
import { Driver, type EngineInput } from "./engine/driver";
import { ringLabels } from "./engine/instrument";
import { Arcs, Particles } from "./engine/particles";
import { placeOnCpu } from "./engine/place";
import { engineUniforms, type EngineUniforms } from "./engine/shaders";
import { GeodesicShell, IngestStream, Probe, StageRing } from "./engine/shell";
import type { Pillar } from "./geometry";
import { QUALITY_LABEL, type Palette, type Quality, type Styling } from "./model";
import { Dendrites, Signals } from "./neural";
import { KEYS, still, type Nudge } from "./nudge";
import { LabelProjector, Marker, Reticle, ReticleProjector } from "./overlays";
import { prefersReducedMotion } from "./palette";
import { Skyline } from "./skyline";
import { useSynapses } from "./synapses";

type Vec3 = [number, number, number];

const APPROACH = 2.4;
const NONE: RefObject<THREE.Vector3 | null> = { current: null };
const HOME: Vec3 = [0, 0.7, 4.4];
const SHELL_DETAIL: Record<Quality, number> = { 0: 1, 1: 2, 2: 3 };
const STREAM: Record<Quality, number> = { 0: 140, 1: 300, 2: 520 };

export interface SceneProps {
  positions: Float32Array;
  morphTarget?: Float32Array | null;
  morph?: RefObject<number>;
  styling: Styling;
  engine: EngineInput;
  palette: Palette;
  selected: number | null;
  hovered?: number | null;
  labels: { position: Vec3; text: string }[];
  labelLayer: RefObject<HTMLDivElement | null>;
  autoRotate: boolean;
  instrument?: boolean;
  neighbours?: boolean;
  signals?: boolean;
  home?: Vec3;
  resetKey?: number;
  reticle?: { title: string; lines: string[] } | null;
  pillars?: Pillar[];
  focusPillar?: number | null;
  onPillarHover?: (pillar: Pillar | null, x: number, y: number) => void;
  onPillarPick?: (pillar: Pillar) => void;
  onQuality?: (label: string) => void;
  onHover: (index: number | null, x: number, y: number) => void;
  onSelect: (index: number | null) => void;
}

function Network({ positions, styling, dark, signals }: { positions: Float32Array; styling: Styling; dark: boolean; signals: number }) {
  const { pairs, edges } = useSynapses(positions, styling);
  return (
    <>
      <Dendrites positions={positions} styling={styling} pairs={pairs} dark={dark} />
      {signals > 0 && <Signals positions={positions} pairs={pairs} edges={edges} dark={dark} count={signals} />}
    </>
  );
}

function Tracker({
  uniforms,
  engine,
  positions,
  selected,
  hovered,
  focusRef,
  pickRef,
  hoverRef,
}: {
  uniforms: EngineUniforms;
  engine: EngineInput;
  positions: Float32Array;
  selected: number | null;
  hovered: number | null;
  focusRef: RefObject<THREE.Vector3 | null>;
  pickRef: RefObject<THREE.Vector3 | null>;
  hoverRef: RefObject<THREE.Vector3 | null>;
}) {
  const a = useMemo(() => new THREE.Vector3(), []);
  const b = useMemo(() => new THREE.Vector3(), []);
  useFrame(() => {
    const layer = engine.layer;
    pickRef.current = selected !== null ? placeOnCpu(uniforms, layer, positions, selected, a) : null;
    hoverRef.current = hovered !== null && hovered !== selected ? placeOnCpu(uniforms, layer, positions, hovered, b) : null;
    focusRef.current = pickRef.current ?? (layer.members.length ? uniforms.uProbe.value : null);
  }, -0.5);
  return null;
}

export function Scene(props: SceneProps) {
  const { palette, engine } = props;
  const dark = palette.dark;
  const home = props.home ?? HOME;
  const ink = dark ? "#ffffff" : "#000000";
  const start: Vec3 = prefersReducedMotion() ? home : [home[0] * 2.2 + 1.2, home[1] + 1.6, home[2] * 2.2];
  const [quality, setQuality] = useState<Quality>(2);
  const bloom = dark && quality > 0;
  const onQuality = props.onQuality;
  useEffect(() => onQuality?.(`${QUALITY_LABEL[quality]}${bloom ? " · bloom" : ""}`), [onQuality, quality, bloom]);
  const uniforms = useMemo(() => engineUniforms(palette), [palette]);
  const reticleLayer = useRef<HTMLDivElement>(null);
  const phaseLayer = useRef<HTMLDivElement>(null);
  const focus = useRef<THREE.Vector3 | null>(null);
  const pick = useRef<THREE.Vector3 | null>(null);
  const hover = useRef<THREE.Vector3 | null>(null);
  const nudgeRef = useRef<Nudge>(still());
  const phases = useMemo(() => (props.instrument ? ringLabels(engine.timeline, formatMs) : []), [props.instrument, engine.timeline]);
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = KEYS[e.key];
    if (!step) return;
    e.preventDefault();
    const scale = e.shiftKey ? 0.35 : 0.12;
    const n = nudgeRef.current;
    nudgeRef.current = {
      theta: n.theta + (step.theta ?? 0) * scale,
      phi: n.phi + (step.phi ?? 0) * scale,
      zoom: n.zoom + (step.zoom ?? 0),
      interrupted: true,
    };
  };
  const signalCount = props.signals && quality === 2 && !engine.layer.members.length ? 220 : 0;
  return (
    <>
      <Canvas
        tabIndex={0}
        onKeyDown={onKeyDown}
        camera={{ position: start, fov: 50, near: 0.01, far: 50 }}
        dpr={quality === 2 ? [1, 2] : 1}
        gl={{ antialias: quality > 0, alpha: true, powerPreference: "high-performance" }}
        aria-label="Three-dimensional particle map of every chunk in the index. Drag or use the arrow keys to orbit, plus and minus to zoom."
      >
        <Driver uniforms={uniforms} input={engine} quality={quality} />
        <Tracker uniforms={uniforms} engine={engine} positions={props.positions} selected={props.selected} hovered={props.hovered ?? null} focusRef={focus} pickRef={pick} hoverRef={hover} />
        {props.instrument && (
          <>
            <GeodesicShell positions={props.positions} layer={engine.layer} detail={SHELL_DETAIL[quality]} dark={dark} uniforms={uniforms} />
            <StageRing timeline={engine.timeline} palette={palette} uniforms={uniforms} dark={dark} />
            {!engine.still && <IngestStream count={STREAM[quality]} dark={dark} uniforms={uniforms} />}
          </>
        )}
        {props.neighbours && quality > 0 && <Network positions={props.positions} styling={props.styling} dark={dark} signals={signalCount} />}
        <Arcs positions={props.positions} layer={engine.layer} dark={dark} uniforms={uniforms} />
        <Particles
          positions={props.positions}
          morphTarget={props.morphTarget}
          morph={props.morph}
          styling={props.styling}
          layer={engine.layer}
          fresh={engine.fresh}
          still={engine.still}
          dark={dark}
          uniforms={uniforms}
          onHover={props.onHover}
          onSelect={props.onSelect}
        />
        <Probe layer={engine.layer} dark={dark} uniforms={uniforms} />
        {props.pillars && props.pillars.length > 0 && (
          <Skyline pillars={props.pillars} focus={props.focusPillar ?? null} ink={ink} onHover={props.onPillarHover} onPick={props.onPillarPick} />
        )}
        {!props.reticle && <Marker track={pick} color={ink} radius={0.05} />}
        <Marker track={hover} color={ink} radius={0.028} />
        <Controls
          target={focus}
          autoRotate={props.autoRotate}
          home={home}
          resetKey={props.resetKey ?? 0}
          nudgeRef={nudgeRef}
          approach={engine.layer.members.length ? APPROACH : null}
          approachKey={engine.layer.anchor.join(",")}
        />
        <LabelProjector labels={props.labels} layer={props.labelLayer} />
        <LabelProjector labels={phases} layer={phaseLayer} />
        <ReticleProjector track={props.reticle ? pick : NONE} layerRef={reticleLayer} />
        <AdaptiveQuality quality={quality} onChange={setQuality} />
        {bloom && <Bloom />}
      </Canvas>
      <div ref={phaseLayer} className="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden>
        {phases.map((l) => (
          <span key={l.key} className="label-mono absolute left-0 top-0 whitespace-nowrap rounded-sm bg-bg/85 px-1 py-px text-[9px] text-muted">
            {l.text}
          </span>
        ))}
      </div>
      <div ref={reticleLayer} className="pointer-events-none absolute left-0 top-0 z-[5] opacity-0" aria-hidden>
        {props.reticle && props.selected !== null && <Reticle key={props.selected} title={props.reticle.title} lines={props.reticle.lines} />}
      </div>
    </>
  );
}

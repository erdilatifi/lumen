import { useFrame } from "@react-three/fiber";
import type { RefObject } from "react";
import type { QueryLayer } from "./roles";
import type { EngineUniforms } from "./shaders";
import { progress, type Timeline } from "./timeline";

export interface Clock {
  clock: number;
  playing: boolean;
}

export interface Ingest {
  active: boolean;
  progress: number;
}

export interface EngineInput {
  timeline: Timeline | null;
  layer: QueryLayer;
  clock: RefObject<Clock>;
  fresh: Uint8Array | null;
  ingest: Ingest;
  paused: boolean;
  still: boolean;
  density: number;
}

const DENSITY_BY_QUALITY = [0.45, 0.75, 1] as const;

function applyTimeline(u: EngineUniforms, timeline: Timeline | null, clock: number) {
  const p = timeline?.phases ?? {};
  u.uClock.value = clock;
  u.uPhaseA.value.set(progress(p.probe, clock), progress(p.dense, clock), progress(p.keyword, clock), progress(p.fusion, clock));
  const abstain = timeline?.abstainAt != null ? Math.min(1, Math.max(0, (clock - timeline.abstainAt) / 0.9)) : 0;
  u.uPhaseB.value.set(progress(p.rerank, clock), progress(p.pack, clock), progress(p.verify, clock), abstain);
}

const SETTLE_S = 1;

function step(u: EngineUniforms, input: EngineInput, quality: 0 | 1 | 2, height: number, dpr: number, raw: number) {
  const delta = Math.min(raw, 0.1);
  const c = input.clock.current;
  if (!input.paused && !input.still) u.uTime.value += delta;
  const end = input.timeline ? input.timeline.total + SETTLE_S : Infinity;
  if (input.still && c.playing && input.timeline) c.clock = end;
  else if (c.playing && !input.paused) c.clock = Math.min(end, c.clock + delta);
  u.uMotion.value = input.still ? 0 : 1;
  u.uDensity.value = input.density * DENSITY_BY_QUALITY[quality];
  u.uScale.value = height * dpr * 0.018;
  u.uProbe.value.set(...input.layer.anchor);
  const goal = input.ingest.active ? 1 : 0;
  u.uIngest.value += (goal - u.uIngest.value) * Math.min(1, delta * 2.5);
  u.uRing.value.x = input.ingest.active ? input.ingest.progress : -1;
  u.uRing.value.y = input.timeline ? 1 : 0;
  applyTimeline(u, input.timeline, c.clock);
}

export function Driver({ uniforms, input, quality }: { uniforms: EngineUniforms; input: EngineInput; quality: 0 | 1 | 2 }) {
  useFrame(({ size, gl }, delta) => step(uniforms, input, quality, size.height, gl.getPixelRatio(), delta), -1);
  return null;
}

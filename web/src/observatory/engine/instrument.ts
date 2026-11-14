import type { Palette, Rgb } from "../model";
import { PHASES, type PhaseKey, type Timeline } from "./timeline";

export const RING_RADIUS = 1.62;
export const RING_TICKS = 168;
export const SHELL_RADIUS = 1.4;
export const MIN_LABEL_SPAN = 0.06;

export const PARALLEL: ReadonlySet<PhaseKey> = new Set(["keyword", "verify"]);

export function ringAngle(frac: number) {
  return Math.PI - frac * Math.PI * 2;
}

export function ringPoint(frac: number, radius = RING_RADIUS): [number, number, number] {
  const a = ringAngle(frac);
  return [Math.cos(a) * radius, 0, Math.sin(a) * radius];
}

export function phaseColor(key: PhaseKey, palette: Palette): Rgb {
  if (key === "probe" || key === "dense") return palette.dense;
  if (key === "keyword") return palette.keyword;
  if (key === "verify") return palette.supported;
  if (key === "generate") return palette.faint;
  return palette.fused;
}

export interface RingPaint {
  color: Float32Array;
  lit: Float32Array;
  on: Float32Array;
}

export function paintRing(timeline: Timeline | null, palette: Palette, ticks = RING_TICKS): RingPaint {
  const color = new Float32Array(ticks * 2 * 3);
  const lit = new Float32Array(ticks * 2).fill(1e9);
  const on = new Float32Array(ticks * 2);
  if (!timeline || timeline.total <= 0) return { color, lit, on };
  for (let row = 0; row < 2; row++) {
    for (let t = 0; t < ticks; t++) {
      const at = ((t + 0.5) / ticks) * timeline.total;
      const i = row * ticks + t;
      for (const p of PHASES) {
        const s = timeline.phases[p.key];
        if (!s || PARALLEL.has(p.key) !== (row === 1) || at < s.start || at >= s.end) continue;
        color.set(phaseColor(p.key, palette), i * 3);
        lit[i] = at;
        on[i] = 1;
      }
    }
  }
  if (timeline.abstainAt !== null) {
    for (let t = 0; t < ticks; t++) {
      const at = ((t + 0.5) / ticks) * timeline.total;
      if (at < timeline.abstainAt) continue;
      color.set(palette.partial, t * 3);
      lit[t] = at;
      on[t] = 1;
    }
  }
  return { color, lit, on };
}

export interface PhaseLabel {
  key: string;
  text: string;
  position: [number, number, number];
}

export function ringLabels(timeline: Timeline | null, format: (ms: number) => string): PhaseLabel[] {
  if (!timeline || timeline.total <= 0) return [];
  const out: PhaseLabel[] = PHASES.flatMap((p) => {
    const s = timeline.phases[p.key];
    if (!s || (s.end - s.start) / timeline.total < MIN_LABEL_SPAN) return [];
    const frac = s.start / timeline.total;
    const radius = RING_RADIUS + (PARALLEL.has(p.key) ? -0.2 : 0.2);
    return [{ key: p.key, text: `${p.label} ${format(s.ms)}`, position: ringPoint(frac + 0.004, radius) }];
  });
  if (timeline.abstainAt !== null) out.push({ key: "abstain", text: "abstain", position: ringPoint(timeline.abstainAt / timeline.total, RING_RADIUS + 0.2) });
  return out;
}

export function directionHistogram(positions: Float32Array, directions: Float32Array, members?: number[]) {
  const dirs = directions.length / 3;
  const counts = new Float32Array(dirs);
  const visit = (i: number) => {
    const x = positions[i * 3]!;
    const y = positions[i * 3 + 1]!;
    const z = positions[i * 3 + 2]!;
    const l = Math.hypot(x, y, z) || 1;
    let best = 0;
    let bestDot = -2;
    for (let d = 0; d < dirs; d++) {
      const dot = (x * directions[d * 3]! + y * directions[d * 3 + 1]! + z * directions[d * 3 + 2]!) / l;
      if (dot > bestDot) {
        bestDot = dot;
        best = d;
      }
    }
    counts[best]! += 1;
  };
  if (members) members.forEach(visit);
  else for (let i = 0; i < positions.length / 3; i++) visit(i);
  return counts;
}

export function uniqueDirections(vertices: ArrayLike<number>) {
  const seen = new Map<string, [number, number, number]>();
  for (let i = 0; i < vertices.length; i += 3) {
    const v: [number, number, number] = [vertices[i]!, vertices[i + 1]!, vertices[i + 2]!];
    const l = Math.hypot(...v) || 1;
    const n: [number, number, number] = [v[0] / l, v[1] / l, v[2] / l];
    seen.set(n.map((c) => c.toFixed(4)).join(","), n);
  }
  return Float32Array.from([...seen.values()].flat());
}

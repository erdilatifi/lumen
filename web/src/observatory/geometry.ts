import type { ProjectionMeta } from "@/api/types";
import { normalisePoint, type EvalMap } from "./model";

export function documentThreads(documents: ArrayLike<number>, starts: ArrayLike<number>): Uint32Array {
  const order = Array.from({ length: documents.length }, (_, i) => i).sort((a, b) => documents[a]! - documents[b]! || starts[a]! - starts[b]!);
  const pairs: number[] = [];
  for (let k = 1; k < order.length; k++) {
    const from = order[k - 1]!;
    const to = order[k]!;
    if (documents[from] === documents[to]) pairs.push(from, to);
  }
  return Uint32Array.from(pairs);
}

export interface Pillar {
  id: number;
  label: string;
  base: [number, number];
  centroid: [number, number, number];
  missRate: number;
  missed: number;
  total: number;
}

export function skylinePillars(map: EvalMap, meta: ProjectionMeta, centres?: Map<number, Vec3>): Pillar[] {
  return [...map.byCluster.entries()].flatMap(([id, counts]) => {
    const cluster = meta.clusters.find((c) => c.id === id);
    const total = counts.found + counts.partial + counts.missed;
    if (!cluster || !total) return [];
    const centroid = centres?.get(id) ?? normalisePoint(cluster.centroid, meta.bounds);
    return [{ id, label: cluster.label, base: [centroid[0], centroid[2]], centroid, missRate: counts.missed / total, missed: counts.missed, total }];
  });
}

export type Vec3 = [number, number, number];

export function fibonacciSphere(count: number): Float32Array {
  const out = new Float32Array(count * 3);
  const golden = Math.PI * (3 - Math.sqrt(5));
  for (let i = 0; i < count; i++) {
    const y = 1 - (2 * (i + 0.5)) / count;
    const r = Math.sqrt(1 - y * y);
    out.set([Math.cos(golden * i) * r, y, Math.sin(golden * i) * r], i * 3);
  }
  return out;
}

export interface Envelope {
  centre: Vec3;
  radius: number;
  bins: Uint16Array;
  counts: Uint32Array;
}

export function cloudEnvelope(positions: Float32Array, directions: Float32Array, coverage = 0.98): Envelope {
  const n = positions.length / 3;
  const centre: Vec3 = [0, 0, 0];
  for (let i = 0; i < n * 3; i++) centre[(i % 3) as 0 | 1 | 2] += positions[i]! / n;
  const distances = new Float32Array(n);
  const bins = new Uint16Array(n);
  const counts = new Uint32Array(directions.length / 3);
  for (let i = 0; i < n; i++) {
    const dx = positions[i * 3]! - centre[0];
    const dy = positions[i * 3 + 1]! - centre[1];
    const dz = positions[i * 3 + 2]! - centre[2];
    distances[i] = Math.hypot(dx, dy, dz);
    let best = 0;
    let bestDot = -Infinity;
    for (let d = 0; d < counts.length; d++) {
      const dot = directions[d * 3]! * dx + directions[d * 3 + 1]! * dy + directions[d * 3 + 2]! * dz;
      if (dot > bestDot) {
        bestDot = dot;
        best = d;
      }
    }
    bins[i] = best;
    counts[best]!++;
  }
  const sorted = distances.sort();
  return { centre, radius: sorted[Math.floor(coverage * (n - 1))] ?? 1, bins, counts };
}

export interface Cell {
  id: number;
  centre: Vec3;
  radius: number;
  size: number;
}

export function clusterCells(positions: Float32Array, clusters: ArrayLike<number>): Cell[] {
  const sums = new Map<number, { s: Vec3; q: number; n: number }>();
  for (let i = 0; i < clusters.length; i++) {
    const id = clusters[i]!;
    const acc = sums.get(id) ?? { s: [0, 0, 0], q: 0, n: 0 };
    for (let a = 0; a < 3; a++) {
      const v = positions[i * 3 + a]!;
      acc.s[a as 0 | 1 | 2] += v;
      acc.q += v * v;
    }
    acc.n++;
    sums.set(id, acc);
  }
  return [...sums.entries()].map(([id, { s, q, n }]) => {
    const centre = s.map((v) => v / n) as Vec3;
    const spread = q / n - (centre[0] ** 2 + centre[1] ** 2 + centre[2] ** 2);
    return { id, centre, radius: Math.sqrt(Math.max(spread, 0)), size: n };
  });
}

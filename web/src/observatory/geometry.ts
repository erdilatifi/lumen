import type { ProjectionMeta } from "@/api/types";
import { normalisePoint, type EvalMap } from "./model";

export function nearestPairs(positions: Float32Array, k: number, maxDistance: number): Uint32Array {
  const count = positions.length / 3;
  const cell = maxDistance;
  const key = (x: number, y: number, z: number) => `${x},${y},${z}`;
  const grid = new Map<string, number[]>();
  const cellOf = (i: number) => [0, 1, 2].map((a) => Math.floor(positions[i * 3 + a]! / cell)) as [number, number, number];
  for (let i = 0; i < count; i++) {
    const k3 = key(...cellOf(i));
    const bucket = grid.get(k3);
    if (bucket) bucket.push(i);
    else grid.set(k3, [i]);
  }
  const seen = new Set<number>();
  const pairs: number[] = [];
  const limit = maxDistance * maxDistance;
  for (let i = 0; i < count; i++) {
    const [cx, cy, cz] = cellOf(i);
    const best: { j: number; d: number }[] = [];
    for (let dx = -1; dx <= 1; dx++)
      for (let dy = -1; dy <= 1; dy++)
        for (let dz = -1; dz <= 1; dz++)
          for (const j of grid.get(key(cx + dx, cy + dy, cz + dz)) ?? []) {
            if (j === i) continue;
            const ex = positions[j * 3]! - positions[i * 3]!;
            const ey = positions[j * 3 + 1]! - positions[i * 3 + 1]!;
            const ez = positions[j * 3 + 2]! - positions[i * 3 + 2]!;
            const d = ex * ex + ey * ey + ez * ez;
            if (d > limit || d === 0) continue;
            best.push({ j, d });
          }
    best.sort((a, b) => a.d - b.d);
    for (const { j } of best.slice(0, k)) {
      const id = Math.min(i, j) * count + Math.max(i, j);
      if (seen.has(id)) continue;
      seen.add(id);
      pairs.push(i, j);
    }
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

export function skylinePillars(map: EvalMap, meta: ProjectionMeta): Pillar[] {
  return [...map.byCluster.entries()].flatMap(([id, counts]) => {
    const cluster = meta.clusters.find((c) => c.id === id);
    const total = counts.found + counts.partial + counts.missed;
    if (!cluster || !total) return [];
    const centroid = normalisePoint(cluster.centroid, meta.bounds);
    return [{ id, label: cluster.label, base: [centroid[0], centroid[2]], centroid, missRate: counts.missed / total, missed: counts.missed, total }];
  });
}

export function adjacency(pairs: Uint32Array, count: number): number[][] {
  const out: number[][] = Array.from({ length: count }, () => []);
  for (let e = 0; e < pairs.length / 2; e++) {
    out[pairs[e * 2]!]!.push(e);
    out[pairs[e * 2 + 1]!]!.push(e);
  }
  return out;
}

export function bend(e: number) {
  const h = Math.sin((e + 1) * 12.9898) * 43758.5453;
  return (h - Math.floor(h) - 0.5) * 0.7;
}

export function dendrite(positions: Float32Array, a: number, b: number, curve: number, t: number, out: Float32Array, at = 0) {
  const ax = positions[a * 3]!, ay = positions[a * 3 + 1]!, az = positions[a * 3 + 2]!;
  const bx = positions[b * 3]!, by = positions[b * 3 + 1]!, bz = positions[b * 3 + 2]!;
  const dx = bx - ax, dy = by - ay, dz = bz - az;
  const nx = dy - dz, ny = dz - dx, nz = dx - dy;
  const nl = Math.hypot(nx, ny, nz) || 1;
  const len = Math.hypot(dx, dy, dz);
  const cx = (ax + bx) / 2 + (nx / nl) * len * curve;
  const cy = (ay + by) / 2 + (ny / nl) * len * curve;
  const cz = (az + bz) / 2 + (nz / nl) * len * curve;
  const u = 1 - t;
  out[at] = u * u * ax + 2 * u * t * cx + t * t * bx;
  out[at + 1] = u * u * ay + 2 * u * t * cy + t * t * by;
  out[at + 2] = u * u * az + 2 * u * t * cz + t * t * bz;
}

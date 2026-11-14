import type { Source, Verdict } from "@/api/types";
import type { Located } from "../model";
import type { ClaimMark } from "./timeline";

export type Vec3 = [number, number, number];

export const VERDICT_CODE: Record<Verdict, number> = { supported: 1, partial: 2, unsupported: 3 };

export interface QueryLayer {
  anchor: Vec3;
  orbitA: Float32Array;
  orbitB: Float32Array;
  role: Float32Array;
  verdict: Float32Array;
  members: number[];
}

const GOLDEN = Math.PI * (3 - Math.sqrt(5));
export const ORBIT_INNER = 0.16;
export const ORBIT_SPAN = 0.5;
export const NORMAL: Vec3 = normalise([0.28, 1, 0.18]);

function normalise(v: Vec3): Vec3 {
  const l = Math.hypot(...v) || 1;
  return [v[0] / l, v[1] / l, v[2] / l];
}

function cross(a: Vec3, b: Vec3): Vec3 {
  return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
}

export const U = normalise(cross(NORMAL, [0, 0, 1]));
export const V = cross(NORMAL, U);

export function orbitRadius(rank: number, count: number) {
  return ORBIT_INNER + ORBIT_SPAN * (count > 1 ? Math.min(rank, count - 1) / (count - 1) : 0);
}

export function orbitSlot(anchor: Vec3, rank: number, count: number, out: Float32Array, at: number) {
  const r = orbitRadius(rank, count);
  const a = rank * GOLDEN;
  const lift = Math.sin(rank * 1.7) * 0.025;
  for (let k = 0; k < 3; k++) out[at + k] = anchor[k]! + (U[k]! * Math.cos(a) + V[k]! * Math.sin(a)) * r + NORMAL[k]! * lift;
}

export function chunkTags(sources: Source[]): Map<string, string> {
  const map = new Map<string, string>();
  sources.forEach((s) => s.chunk_ids.forEach((id) => map.set(id, s.tag)));
  return map;
}

export function verdictsByPoint(located: Located[], tags: Map<string, string>, claims: ClaimMark[]) {
  const byTag = new Map<string, number[]>();
  for (const { hit, index } of located) {
    const tag = tags.get(hit.chunk.id);
    if (!tag) continue;
    byTag.set(tag, [...(byTag.get(tag) ?? []), index]);
  }
  const out = new Map<number, { code: number; first: number; final: number; start: number }>();
  for (const claim of [...claims].sort((a, b) => a.at - b.at)) {
    const code = VERDICT_CODE[claim.verdict];
    for (const tag of claim.tags) {
      for (const index of byTag.get(tag) ?? []) {
        const prev = out.get(index);
        if (!prev) out.set(index, { code, first: claim.at, final: claim.at, start: code });
        else if (code > prev.code) out.set(index, { ...prev, code, final: claim.at });
      }
    }
  }
  return out;
}

const norm = (rank: number | null | undefined, count: number) => (rank == null ? -1 : count > 1 ? Math.min(1, rank / (count - 1)) : 0);

export function queryLayer(count: number, located: Located[], anchor: Vec3, tags: Map<string, string>, claims: ClaimMark[]): QueryLayer {
  const orbitA = new Float32Array(count * 3);
  const orbitB = new Float32Array(count * 3);
  const role = new Float32Array(count * 4).fill(-1);
  const verdict = new Float32Array(count * 4);
  for (let i = 0; i < count; i++) role[i * 4 + 3] = 0;
  const n = located.length;
  const denseCount = located.filter((l) => l.hit.dense_rank != null).length;
  const keywordCount = located.filter((l) => l.hit.keyword_rank != null).length;
  const byFused = [...located].sort((a, b) => a.hit.fused_rank - b.hit.fused_rank);
  const byFinal = [...located].sort((a, b) => a.hit.rank - b.hit.rank);
  byFused.forEach((l, slot) => orbitSlot(anchor, slot, n, orbitA, l.index * 3));
  byFinal.forEach((l, slot) => orbitSlot(anchor, slot, n, orbitB, l.index * 3));
  for (const { hit, index } of located) {
    role[index * 4] = norm(hit.dense_rank, denseCount);
    role[index * 4 + 1] = norm(hit.keyword_rank, keywordCount);
    role[index * 4 + 2] = norm(byFused.findIndex((l) => l.index === index), n);
    role[index * 4 + 3] = hit.in_context ? 1 : 0;
  }
  verdictsByPoint(located, tags, claims).forEach((v, index) => verdict.set([v.code, v.first, v.final, v.start], index * 4));
  return { anchor, orbitA, orbitB, role, verdict, members: located.map((l) => l.index) };
}

export function emptyLayer(count: number): QueryLayer {
  const role = new Float32Array(count * 4).fill(-1);
  for (let i = 0; i < count; i++) role[i * 4 + 3] = 0;
  return { anchor: [0, 0, 0], orbitA: new Float32Array(count * 3), orbitB: new Float32Array(count * 3), role, verdict: new Float32Array(count * 4), members: [] };
}

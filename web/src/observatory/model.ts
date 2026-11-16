import type { CaseRow, ClaimCheck, EvalCase, Hit, ProjectionMeta, Verdict } from "@/api/types";
import { weightedCentre, type ProjectionBuffer } from "@/lib/projection";

export type Rgb = [number, number, number];

export interface Palette {
  dark: boolean;
  dense: Rgb;
  keyword: Rgb;
  fused: Rgb;
  supported: Rgb;
  partial: Rgb;
  unsupported: Rgb;
  faint: Rgb;
  clusters: Rgb[];
}

export interface Styling {
  colors: Float32Array;
  sizes: Float32Array;
  alphas: Float32Array;
  shapes: Float32Array;
}

export const SHAPE = { dense: 0, keyword: 1, both: 2 } as const;

export interface Link {
  to: number;
  color: Rgb;
  strength: number;
}

export const STAGES = [
  { key: "query", label: "Query", hint: "The question is embedded and placed among the chunks." },
  { key: "dense", label: "Dense", hint: "Nearest chunks by embedding similarity." },
  { key: "keyword", label: "Keyword", hint: "Chunks that match the query terms under BM25." },
  { key: "fusion", label: "Fusion", hint: "Reciprocal rank fusion merges both lists; size shows rank." },
  { key: "packed", label: "Packed", hint: "Chunks that fit the token budget and reached the model." },
] as const;

export type Outcome = "found" | "partial" | "missed";

const BASE_SIZE = 1;

export function hslToRgb(h: number, s: number, l: number): Rgb {
  const k = (n: number) => (n + h * 12) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  return [f(0), f(8), f(4)];
}

const LIGHTNESS = { dark: [0.86, 0.66, 0.5], light: [0.14, 0.32, 0.5] };

export function clusterColors(count: number, dark: boolean): Rgb[] {
  const steps = dark ? LIGHTNESS.dark : LIGHTNESS.light;
  return Array.from({ length: Math.max(count, 1) }, (_, i) =>
    hslToRgb(((i * 0.381966) % 1 + 0.52) % 1, dark ? 0.16 : 0.2, steps[i % steps.length]!),
  );
}

export function hexToRgb(hex: string): Rgb {
  const h = hex.trim().replace("#", "");
  const full = h.length === 3 ? [...h].map((c) => c + c).join("") : h;
  const n = Number.parseInt(full, 16);
  return Number.isNaN(n) ? [0.5, 0.5, 0.5] : [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

const GRID = 24;
const COLUMN_CALM = 30;
const CROWD_FLOOR = 0.02;
const FACES = [
  [0, 1],
  [1, 2],
  [0, 2],
] as const;

export function crowding(positions: Float32Array): Float32Array {
  const count = positions.length / 3;
  const lo = [Infinity, Infinity, Infinity];
  const hi = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < positions.length; i++) {
    lo[i % 3] = Math.min(lo[i % 3]!, positions[i]!);
    hi[i % 3] = Math.max(hi[i % 3]!, positions[i]!);
  }
  const bin = (i: number, c: number) => Math.min(GRID - 1, Math.floor(((positions[i * 3 + c]! - lo[c]!) / (hi[c]! - lo[c]! || 1)) * GRID));
  const columns = FACES.map(([u, v]) => {
    const cells = new Uint32Array(count);
    const occupancy = new Uint32Array(GRID * GRID);
    for (let i = 0; i < count; i++) {
      cells[i] = bin(i, u) * GRID + bin(i, v);
      occupancy[cells[i]!]!++;
    }
    return { cells, occupancy };
  });
  const crowd = new Float32Array(count);
  for (let i = 0; i < count; i++) {
    const depth = columns.reduce((sum, { cells, occupancy }) => sum + occupancy[cells[i]!]!, 0) / FACES.length;
    crowd[i] = Math.min(1, Math.max(CROWD_FLOOR, COLUMN_CALM / depth));
  }
  return crowd;
}

function blank(count: number): Styling {
  return { colors: new Float32Array(count * 3), sizes: new Float32Array(count), alphas: new Float32Array(count), shapes: new Float32Array(count) };
}

function paint(s: Styling, i: number, color: Rgb, size: number, alpha: number) {
  s.colors[i * 3] = color[0];
  s.colors[i * 3 + 1] = color[1];
  s.colors[i * 3 + 2] = color[2];
  s.sizes[i] = size;
  s.alphas[i] = alpha;
}

export function clusterColor(p: ProjectionBuffer, palette: Palette, i: number): Rgb {
  const c = p.clusters[i] ?? 0;
  return palette.clusters[c % palette.clusters.length] ?? palette.faint;
}

function baseColor(s: Styling, p: ProjectionBuffer, palette: Palette, i: number, tints: Float32Array | null) {
  if (tints) s.colors.set(tints.subarray(i * 3, i * 3 + 3), i * 3);
  else s.colors.set(clusterColor(p, palette, i), i * 3);
}

export function exploreStyle(p: ProjectionBuffer, palette: Palette, focus: number | null = null, tints: Float32Array | null = null): Styling {
  const s = blank(p.count);
  const crowd = crowding(p.positions);
  for (let i = 0; i < p.count; i++) {
    const inFocus = focus === null || p.clusters[i] === focus;
    const size = BASE_SIZE * Math.sqrt(crowd[i]!);
    s.sizes[i] = inFocus ? size : size * 0.7;
    s.alphas[i] = (inFocus ? 0.6 : 0.12) * crowd[i]!;
    baseColor(s, p, palette, i, tints);
  }
  return s;
}

export type Provenance = "both" | "dense" | "keyword";

export function provenance(hit: Hit): Provenance {
  if (hit.dense_rank != null && hit.keyword_rank != null) return "both";
  return hit.dense_rank != null ? "dense" : "keyword";
}

export function provenanceColor(hit: Hit, palette: Palette): Rgb {
  return { both: palette.fused, dense: palette.dense, keyword: palette.keyword }[provenance(hit)];
}

export interface Located {
  hit: Hit;
  index: number;
}

export function locateHits(hits: Hit[], index: Map<number, number>): Located[] {
  return hits.flatMap((hit) => {
    const i = index.get(hit.pk ?? -1);
    return i === undefined ? [] : [{ hit, index: i }];
  });
}

export function queryAnchor(p: ProjectionBuffer, located: Located[]): [number, number, number] | null {
  const top = located.filter((l) => l.hit.dense_rank != null).slice(0, 8);
  const use = top.length ? top : located.slice(0, 8);
  if (!use.length) return null;
  return weightedCentre(
    p,
    use.map((l) => ({ index: l.index, weight: l.hit.dense_score ?? l.hit.fused_score })),
  );
}

function visibleAt(hit: Hit, stage: number) {
  if (stage >= 3) return true;
  if (stage === 2) return hit.dense_rank != null || hit.keyword_rank != null;
  if (stage === 1) return hit.dense_rank != null;
  return false;
}

function stageColor(hit: Hit, stage: number, palette: Palette): Rgb {
  if (stage >= 3) return provenanceColor(hit, palette);
  if (stage === 2 && hit.keyword_rank != null && hit.dense_rank == null) return palette.keyword;
  if (stage === 2 && hit.keyword_rank != null) return palette.fused;
  return palette.dense;
}

function stageShape(hit: Hit, stage: number): number {
  if (stage < 2 || hit.keyword_rank == null) return SHAPE.dense;
  return hit.dense_rank == null ? SHAPE.keyword : SHAPE.both;
}

export function replayStyle(p: ProjectionBuffer, palette: Palette, located: Located[], stage: number, tints: Float32Array | null = null): Styling {
  const s = blank(p.count);
  const crowd = crowding(p.positions);
  for (let i = 0; i < p.count; i++) {
    s.sizes[i] = BASE_SIZE * 0.7 * Math.sqrt(crowd[i]!);
    s.alphas[i] = (stage === 0 ? 0.35 : 0.08) * crowd[i]!;
    baseColor(s, p, palette, i, tints);
  }
  for (const { hit, index } of located) {
    if (!visibleAt(hit, stage)) continue;
    const rankBoost = stage >= 3 ? 2.6 - Math.min(hit.rank, 20) * 0.08 : 1.8;
    const packed = stage >= 4 && hit.in_context;
    const faded = stage >= 4 && !hit.in_context;
    paint(s, index, stageColor(hit, stage, palette), packed ? rankBoost * 1.25 : rankBoost, faded ? 0.3 : 1);
    s.shapes[index] = stageShape(hit, stage);
  }
  return s;
}

export function replayLinks(located: Located[], stage: number, palette: Palette): Link[] {
  return located
    .filter(({ hit }) => visibleAt(hit, stage) && (stage < 4 || hit.in_context))
    .map(({ hit, index }) => ({
      to: index,
      color: stageColor(hit, stage, palette),
      strength: stage >= 3 ? Math.max(0.15, 1 - hit.rank / 20) : 0.5,
    }));
}

const verdictRank: Record<Verdict, number> = { unsupported: 0, partial: 1, supported: 2 };

export function sourceVerdicts(claims: ClaimCheck[]): Map<string, Verdict> {
  const out = new Map<string, Verdict>();
  for (const claim of claims)
    for (const tag of claim.cited) {
      const prev = out.get(tag);
      if (!prev || verdictRank[claim.verdict] > verdictRank[prev]) out.set(tag, claim.verdict);
    }
  return out;
}

export function verdictTint(styling: Styling, links: Link[], verdictAt: Map<number, Verdict>, palette: Palette): Link[] {
  verdictAt.forEach((verdict, index) => styling.colors.set(palette[verdict], index * 3));
  return links.map((l) => {
    const verdict = verdictAt.get(l.to);
    return verdict ? { ...l, color: palette[verdict], strength: 1 } : l;
  });
}

export function reach(positions: Float32Array, anchor: [number, number, number], located: Located[]): number {
  let far = 0;
  for (const { hit, index } of located) {
    if (hit.dense_rank == null) continue;
    far = Math.max(far, Math.hypot(positions[index * 3]! - anchor[0], positions[index * 3 + 1]! - anchor[1], positions[index * 3 + 2]! - anchor[2]));
  }
  return far;
}

export interface EvalMap {
  outcomes: Map<number, Outcome>;
  counts: Record<Outcome, number>;
  cases: number;
  byCluster: Map<number, Record<Outcome, number>>;
}

export function outcomeOf(recall: number | undefined): Outcome {
  if (recall === undefined || recall <= 0) return "missed";
  return recall >= 0.5 ? "found" : "partial";
}

const severity: Record<Outcome, number> = { found: 0, partial: 1, missed: 2 };

export function evalMap(p: ProjectionBuffer, meta: ProjectionMeta, cases: EvalCase[], rows: CaseRow[]): EvalMap {
  const docIndex = new Map(meta.documents.map((d, i) => [d.id, i]));
  const pointsByDoc = new Map<number, number[]>();
  for (let i = 0; i < p.count; i++) {
    const d = p.documents[i] ?? 0;
    const list = pointsByDoc.get(d);
    if (list) list.push(i);
    else pointsByDoc.set(d, [i]);
  }
  const recall = new Map(rows.map((r) => [r.case_id, r.recall_at_budget]));
  const outcomes = new Map<number, Outcome>();
  let scored = 0;
  for (const c of cases) {
    if (!recall.has(c.id) || !c.gold_spans.length) continue;
    scored++;
    const outcome = outcomeOf(recall.get(c.id) ?? undefined);
    for (const span of c.gold_spans) {
      const d = docIndex.get(span.document_id);
      if (d === undefined) continue;
      for (const i of pointsByDoc.get(d) ?? []) {
        if ((p.ends[i] ?? 0) <= span.start || (p.starts[i] ?? 0) >= span.end) continue;
        const prev = outcomes.get(i);
        if (!prev || severity[outcome] > severity[prev]) outcomes.set(i, outcome);
      }
    }
  }
  const counts: Record<Outcome, number> = { found: 0, partial: 0, missed: 0 };
  const byCluster = new Map<number, Record<Outcome, number>>();
  outcomes.forEach((o, i) => {
    counts[o]++;
    const c = p.clusters[i] ?? 0;
    const bucket = byCluster.get(c) ?? { found: 0, partial: 0, missed: 0 };
    bucket[o]++;
    byCluster.set(c, bucket);
  });
  return { outcomes, counts, cases: scored, byCluster };
}

export function evalStyle(p: ProjectionBuffer, palette: Palette, map: EvalMap): Styling {
  const s = blank(p.count);
  const crowd = crowding(p.positions);
  const colour: Record<Outcome, Rgb> = { found: palette.supported, partial: palette.partial, missed: palette.unsupported };
  for (let i = 0; i < p.count; i++) {
    const o = map.outcomes.get(i);
    if (o) paint(s, i, colour[o], o === "missed" ? 2 : 1.6, 1);
    else paint(s, i, palette.faint, BASE_SIZE * 0.7 * Math.sqrt(crowd[i]!), (palette.dark ? 0.16 : 0.22) * crowd[i]!);
  }
  return s;
}

export function alignPositions(from: ProjectionBuffer, to: ProjectionBuffer): Float32Array {
  const target = new Map<number, number>();
  to.pks.forEach((pk, i) => target.set(pk, i));
  const out = new Float32Array(from.count * 3);
  for (let i = 0; i < from.count; i++) {
    const j = target.get(from.pks[i] ?? -1);
    for (let a = 0; a < 3; a++) {
      out[i * 3 + a] = j === undefined ? (from.positions[i * 3 + a] ?? 0) : (to.positions[j * 3 + a] ?? 0);
    }
  }
  return out;
}

export function alignByRange(from: ProjectionBuffer, fromDocs: string[], to: ProjectionBuffer, toDocs: string[]): { positions: Float32Array; matched: number } {
  const docOf = new Map(toDocs.map((id, i) => [id, i]));
  const byDoc = new Map<number, number[]>();
  for (let j = 0; j < to.count; j++) {
    const d = to.documents[j] ?? 0;
    const list = byDoc.get(d);
    if (list) list.push(j);
    else byDoc.set(d, [j]);
  }
  byDoc.forEach((list) => list.sort((a, b) => (to.starts[a] ?? 0) - (to.starts[b] ?? 0)));
  const positions = from.positions.slice();
  let matched = 0;
  for (let i = 0; i < from.count; i++) {
    const list = byDoc.get(docOf.get(fromDocs[from.documents[i] ?? 0] ?? "") ?? -1);
    if (!list) continue;
    const j = nearestChunk(list, to, ((from.starts[i] ?? 0) + (from.ends[i] ?? 0)) / 2);
    positions.set(to.positions.subarray(j * 3, j * 3 + 3), i * 3);
    matched++;
  }
  return { positions, matched };
}

function nearestChunk(sorted: number[], p: ProjectionBuffer, mid: number): number {
  let lo = 0;
  let hi = sorted.length - 1;
  while (lo < hi) {
    const m = (lo + hi + 1) >> 1;
    if ((p.starts[sorted[m] ?? 0] ?? 0) <= mid) lo = m;
    else hi = m - 1;
  }
  const centre = (j: number) => ((p.starts[j] ?? 0) + (p.ends[j] ?? 0)) / 2;
  const here = sorted[lo] ?? 0;
  const next = sorted[lo + 1];
  if (next === undefined || (p.ends[here] ?? 0) > mid) return here;
  return Math.abs(centre(next) - mid) < Math.abs(centre(here) - mid) ? next : here;
}

export function mixPositions(a: Float32Array, b: Float32Array, t: number, out: Float32Array) {
  const e = t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2;
  for (let i = 0; i < out.length; i++) out[i] = (a[i] ?? 0) + ((b[i] ?? 0) - (a[i] ?? 0)) * e;
  return out;
}

export function normalisePoint(point: number[], bounds: number[]): [number, number, number] {
  const [x0 = 0, y0 = 0, z0 = 0, x1 = 1, y1 = 1, z1 = 1] = bounds;
  const lo = [x0, y0, z0];
  const span = [x1 - x0 || 1, y1 - y0 || 1, z1 - z0 || 1];
  const scale = 2 / Math.max(...span);
  return [0, 1, 2].map((a) => ((point[a] ?? 0) - ((lo[a] ?? 0) + (span[a] ?? 1) / 2)) * scale) as [number, number, number];
}

export type Quality = 0 | 1 | 2;

export const QUALITY_LABEL: Record<Quality, string> = { 2: "high", 1: "medium", 0: "low" };

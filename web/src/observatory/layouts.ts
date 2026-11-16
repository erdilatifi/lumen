import type { Corpus } from "./corpus";
import { clusterCells, fibonacciSphere, type Cell, type Vec3 } from "./geometry";
import type { Located } from "./model";

export type LayoutKind = "clusters" | "order" | "source" | "relevance";

export interface Group {
  key: string;
  label: string;
  centre: Vec3;
  weight: number;
  region: number | null;
}

export interface Ring {
  radius: number;
  label: string;
}

export interface Layout {
  positions: Float32Array;
  groups: Group[];
  rings: Ring[];
}

const GOLDEN = Math.PI * (3 - Math.sqrt(5));

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

function clusterSlots(k: number): Float32Array {
  if (k > 7) return fibonacciSphere(k);
  const out = new Float32Array(k * 3);
  for (let i = 0; i < k; i++) {
    out[i * 3] = Math.cos((2 * Math.PI * i) / k);
    out[i * 3 + 2] = Math.sin((2 * Math.PI * i) / k);
  }
  return out;
}

function assignSlots(cells: Cell[], slots: Float32Array): Map<number, Vec3> {
  const free = new Set(Array.from({ length: slots.length / 3 }, (_, i) => i));
  const out = new Map<number, Vec3>();
  for (const cell of [...cells].sort((a, b) => b.size - a.size)) {
    const [x, y, z] = cell.centre;
    const norm = Math.hypot(x, y, z) || 1;
    let best = -1;
    let bestDot = -Infinity;
    for (const s of free) {
      const dot = (slots[s * 3]! * x + slots[s * 3 + 1]! * y + slots[s * 3 + 2]! * z) / norm;
      if (dot > bestDot) {
        bestDot = dot;
        best = s;
      }
    }
    free.delete(best);
    out.set(cell.id, [slots[best * 3]!, slots[best * 3 + 1]!, slots[best * 3 + 2]!]);
  }
  return out;
}

function nearestSlotGap(slots: Float32Array): number {
  const k = slots.length / 3;
  let gap = 2;
  for (let a = 0; a < k; a++)
    for (let b = a + 1; b < k; b++)
      gap = Math.min(gap, Math.hypot(slots[a * 3]! - slots[b * 3]!, slots[a * 3 + 1]! - slots[b * 3 + 1]!, slots[a * 3 + 2]! - slots[b * 3 + 2]!));
  return gap;
}

export function crowding(cells: Cell[]): number {
  if (cells.length < 2) return 0;
  let total = 0;
  for (const a of cells) {
    let nearest = Infinity;
    for (const b of cells) if (a !== b) nearest = Math.min(nearest, Math.hypot(a.centre[0] - b.centre[0], a.centre[1] - b.centre[1], a.centre[2] - b.centre[2]));
    total += a.radius / Math.max(nearest, 1e-3);
  }
  return clamp(total / cells.length, 0, 1);
}

export function clusterLayout(corpus: Corpus, spacing: number): Layout {
  const { positions: raw, clusters, count } = corpus;
  const cells = clusterCells(raw, clusters);
  const positions = raw.slice();
  const centres = new Map(cells.map((c) => [c.id, c.centre]));
  if (cells.length > 1) {
    const slots = clusterSlots(cells.length);
    const radius = cells.length > 7 ? 0.85 : 0.75;
    const fit = Math.min(1, (0.42 * nearestSlotGap(slots) * radius) / Math.max(...cells.map((c) => c.radius * 1.6), 1e-3));
    const t = clamp(spacing * (0.35 + crowding(cells)), 0, 1);
    const slotOf = assignSlots(cells, slots);
    for (const cell of cells) {
      const s = slotOf.get(cell.id)!;
      centres.set(cell.id, [cell.centre[0] + (s[0] * radius - cell.centre[0]) * t, cell.centre[1] + (s[1] * radius - cell.centre[1]) * t, cell.centre[2] + (s[2] * radius - cell.centre[2]) * t]);
    }
    const scale = 1 + (fit - 1) * t;
    const cellOf = new Map(cells.map((c) => [c.id, c]));
    for (let i = 0; i < count; i++) {
      const cell = cellOf.get(clusters[i]!)!;
      const centre = centres.get(cell.id)!;
      for (let a = 0; a < 3; a++) positions[i * 3 + a] = centre[a]! + (raw[i * 3 + a]! - cell.centre[a]!) * scale;
    }
  }
  const groups = cells.map((c) => ({ key: `c${c.id}`, label: corpus.clusterLabels.get(c.id) ?? `cluster ${c.id}`, centre: centres.get(c.id)!, weight: c.size, region: c.id }));
  return { positions, groups, rings: [] };
}

function coilLayout(corpus: Corpus, spacing: number): Layout {
  const { reading, clusters, count } = corpus;
  const positions = new Float32Array(count * 3);
  const turns = clamp(count / 40, 2.5, 18);
  const height = 1.2 + spacing * 1.2;
  const members = new Map<number, number[]>();
  for (let j = 0; j < count; j++) {
    const i = reading.order[j]!;
    const t = count > 1 ? j / (count - 1) : 0.5;
    const angle = 2 * Math.PI * turns * t;
    const r = 0.72 * (1 + 0.07 * ((clusters[i]! % 5) - 2));
    positions[i * 3] = Math.cos(angle) * r;
    positions[i * 3 + 1] = (t - 0.5) * height;
    positions[i * 3 + 2] = Math.sin(angle) * r;
    const list = members.get(clusters[i]!);
    if (list) list.push(i);
    else members.set(clusters[i]!, [i]);
  }
  const groups = [...members.entries()].map(([id, list]) => {
    const mid = list[list.length >> 1]!;
    return { key: `c${id}`, label: corpus.clusterLabels.get(id) ?? `cluster ${id}`, centre: [positions[mid * 3]!, positions[mid * 3 + 1]!, positions[mid * 3 + 2]!] as Vec3, weight: list.length, region: id };
  });
  return { positions, groups, rings: [] };
}

function strandLayout(corpus: Corpus, spacing: number): Layout {
  const { reading, lengths, count } = corpus;
  const positions = new Float32Array(count * 3);
  const docs = Array.from(lengths.keys())
    .filter((d) => lengths[d]! > 0)
    .sort((a, b) => (corpus.uris[a] ?? "").localeCompare(corpus.uris[b] ?? ""));
  const cols = Math.ceil(Math.sqrt(docs.length));
  const rows = Math.ceil(docs.length / Math.max(cols, 1));
  const cell = 2.2 / Math.max(cols, rows, 1);
  const coil = cell * (0.34 - 0.2 * spacing);
  const tallest = Math.max(...docs.map((d) => lengths[d]!), 1);
  const groups: Group[] = [];
  docs.forEach((d, slot) => {
    const x = ((slot % cols) - (cols - 1) / 2) * cell;
    const z = (Math.floor(slot / cols) - (rows - 1) / 2) * cell;
    const length = lengths[d]!;
    const height = 0.08 + 1.6 * (length / tallest);
    const from = reading.offsets[d]!;
    for (let k = 0; k < length; k++) {
      const i = reading.order[from + k]!;
      const t = length > 1 ? k / (length - 1) : 0;
      positions[i * 3] = x + Math.cos(k * 0.9) * coil;
      positions[i * 3 + 1] = -0.85 + height * t;
      positions[i * 3 + 2] = z + Math.sin(k * 0.9) * coil;
    }
    groups.push({ key: `d${d}`, label: corpus.titles[d] ?? `document ${d}`, centre: [x, -0.85 + height + 0.06, z], weight: length, region: null });
  });
  return { positions, groups, rings: [] };
}

export function orderLayout(corpus: Corpus, spacing: number): Layout {
  return corpus.profile.shape === "book" ? coilLayout(corpus, spacing) : strandLayout(corpus, spacing);
}

export function sourceLayout(corpus: Corpus, spacing: number): Layout {
  const { reading, documents, count, sources } = corpus;
  const bySource = sources.keys.length > 1;
  const groupOf = (doc: number) => (bySource ? sources.ofDocument[doc]! : doc);
  const members = new Map<number, number[]>();
  for (let j = 0; j < count; j++) {
    const i = reading.order[j]!;
    const g = groupOf(documents[i]!);
    const list = members.get(g);
    if (list) list.push(i);
    else members.set(g, [i]);
  }
  const ranked = [...members.entries()].sort((a, b) => b[1].length - a[1].length);
  const unit = 1.15 / Math.sqrt(Math.max(count, 1));
  const footprint = unit * (1.05 - 0.45 * spacing);
  const positions = new Float32Array(count * 3);
  const groups: Group[] = [];
  let area = 0;
  ranked.forEach(([g, list], rank) => {
    const rho = unit * Math.sqrt(area + list.length / 2);
    area += list.length;
    const cx = Math.cos(rank * GOLDEN) * rho;
    const cz = Math.sin(rank * GOLDEN) * rho;
    const radius = footprint * Math.sqrt(list.length);
    const dome = Math.min(radius * 0.9, 0.9);
    list.forEach((i, j) => {
      const u = Math.sqrt((j + 0.5) / list.length);
      positions[i * 3] = cx + Math.cos(j * GOLDEN) * radius * u;
      positions[i * 3 + 1] = -0.5 + dome * (1 - u * u);
      positions[i * 3 + 2] = cz + Math.sin(j * GOLDEN) * radius * u;
    });
    const label = bySource ? (sources.keys[g] ?? "·") : (corpus.titles[g] ?? `document ${g}`);
    groups.push({ key: `s${g}`, label, centre: [cx, -0.5 + dome + 0.06, cz], weight: list.length, region: null });
  });
  return { positions, groups, rings: [] };
}

export const TIER = { none: 0, retrieved: 1, reranked: 2, packed: 3, cited: 4 } as const;

const BANDS: Record<number, [number, number, string]> = {
  [TIER.cited]: [0.12, 0.28, "cited"],
  [TIER.packed]: [0.34, 0.5, "packed"],
  [TIER.reranked]: [0.56, 0.7, "reranked"],
  [TIER.retrieved]: [0.76, 0.9, "retrieved"],
};

export function relevanceTiers(count: number, located: Located[], cited: Set<string>): Uint8Array {
  const tiers = new Uint8Array(count);
  for (const { hit, index } of located) {
    const tier = cited.has(hit.chunk.id) ? TIER.cited : hit.in_context ? TIER.packed : hit.rerank_score != null ? TIER.reranked : TIER.retrieved;
    tiers[index] = Math.max(tiers[index]!, tier);
  }
  return tiers;
}

export function relevanceLayout(corpus: Corpus, tiers: Uint8Array, anchor: Vec3, spacing: number): Layout {
  const { positions: raw, count } = corpus;
  const distance = new Float32Array(count);
  const low = new Float32Array(5).fill(Infinity);
  const high = new Float32Array(5);
  for (let i = 0; i < count; i++) {
    const d = Math.hypot(raw[i * 3]! - anchor[0], raw[i * 3 + 1]! - anchor[1], raw[i * 3 + 2]! - anchor[2]);
    distance[i] = d;
    low[tiers[i]!] = Math.min(low[tiers[i]!]!, d);
    high[tiers[i]!] = Math.max(high[tiers[i]!]!, d);
  }
  const positions = new Float32Array(count * 3);
  const outer = 0.2 + 0.5 * spacing;
  for (let i = 0; i < count; i++) {
    const tier = tiers[i]!;
    const span = high[tier]! - low[tier]! || 1;
    const share = (distance[i]! - low[tier]!) / span;
    const band = BANDS[tier];
    const r = band ? band[0] + (band[1] - band[0]) * share : 0.98 + outer * share;
    const dx = raw[i * 3]! - anchor[0];
    const dy = raw[i * 3 + 1]! - anchor[1];
    const dz = raw[i * 3 + 2]! - anchor[2];
    const norm = distance[i]! || 1;
    positions[i * 3] = distance[i] ? (dx / norm) * r : 0;
    positions[i * 3 + 1] = distance[i] ? (dy / norm) * r : r;
    positions[i * 3 + 2] = distance[i] ? (dz / norm) * r : 0;
  }
  const rings = Object.entries(BANDS)
    .filter(([tier]) => low[Number(tier)] !== Infinity)
    .map(([, [lo, hi, label]]) => ({ radius: (lo + hi) / 2, label }));
  return { positions, groups: [], rings };
}

export interface LayoutInput {
  kind: LayoutKind;
  spacing: number;
  tiers: Uint8Array | null;
  anchor: Vec3 | null;
}

export function framed(layout: Layout, limit = 1): Layout {
  const p = layout.positions;
  let reach = 0;
  for (let i = 0; i < p.length; i += 3) reach = Math.max(reach, Math.hypot(p[i]!, p[i + 1]!, p[i + 2]!));
  if (reach <= limit) return layout;
  const s = limit / reach;
  for (let i = 0; i < p.length; i++) p[i] = p[i]! * s;
  return {
    positions: p,
    groups: layout.groups.map((g) => ({ ...g, centre: [g.centre[0] * s, g.centre[1] * s, g.centre[2] * s] })),
    rings: layout.rings.map((r) => ({ ...r, radius: r.radius * s })),
  };
}

export function layoutCorpus(corpus: Corpus, { kind, spacing, tiers, anchor }: LayoutInput): Layout {
  if (kind === "order") return framed(orderLayout(corpus, spacing));
  if (kind === "source") return framed(sourceLayout(corpus, spacing));
  if (kind === "relevance" && tiers && anchor) return framed(relevanceLayout(corpus, tiers, anchor, spacing));
  return clusterLayout(corpus, spacing);
}

export function citedChunks(claims: { cited: string[] }[], sources: { tag: string; chunk_ids: string[] }[]): Set<string> {
  const tags = new Set(claims.flatMap((c) => c.cited));
  return new Set(sources.filter((s) => tags.has(s.tag)).flatMap((s) => s.chunk_ids));
}

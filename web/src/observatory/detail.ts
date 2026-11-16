import type { Corpus } from "./corpus";
import { TIER } from "./layouts";
import { clusterColors, type Palette, type Styling } from "./model";

const MAX_GRID = 96;

function gridCells(positions: Float32Array, g: number, out: Int32Array) {
  const n = out.length;
  const lo = [Infinity, Infinity, Infinity];
  const hi = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < n * 3; i++) {
    const a = i % 3;
    lo[a] = Math.min(lo[a]!, positions[i]!);
    hi[a] = Math.max(hi[a]!, positions[i]!);
  }
  const span = Math.max(hi[0]! - lo[0]!, hi[1]! - lo[1]!, hi[2]! - lo[2]!, 1e-6);
  for (let i = 0; i < n; i++) {
    let idx = 0;
    for (let a = 0; a < 3; a++) idx = idx * g + Math.min(g - 1, Math.floor(((positions[i * 3 + a]! - lo[a]!) / span) * g));
    out[i] = idx;
  }
}

export function detailWeights(positions: Float32Array, budget: number): Float32Array {
  const n = positions.length / 3;
  const weights = new Float32Array(n).fill(1);
  if (budget >= n) return weights;
  const cells = new Int32Array(n);
  const stamp = new Int32Array(MAX_GRID ** 3);
  let generation = 0;
  const occupied = (g: number) => {
    gridCells(positions, g, cells);
    generation++;
    let count = 0;
    for (let i = 0; i < n; i++)
      if (stamp[cells[i]!] !== generation) {
        stamp[cells[i]!] = generation;
        count++;
      }
    return count;
  };
  let lo = 1;
  let hi = MAX_GRID;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (occupied(mid) <= budget) lo = mid;
    else hi = mid - 1;
  }
  gridCells(positions, lo, cells);
  const owner = stamp.fill(-1, 0, lo ** 3);
  for (let i = 0; i < n; i++) {
    const cell = cells[i]!;
    if (owner[cell] === -1) owner[cell] = i;
    else {
      weights[owner[cell]!]!++;
      weights[i] = 0;
    }
  }
  return weights;
}

export function applyDetail(styling: Styling, weights: Float32Array) {
  for (let i = 0; i < weights.length; i++) {
    const w = weights[i]!;
    if (w === 0 && styling.alphas[i]! < 0.9) styling.alphas[i] = 0;
    else if (w > 1) styling.sizes[i]! *= 1 + 0.35 * Math.log2(w);
  }
  return styling;
}

export type ColorBy = "cluster" | "document" | "source" | "order" | "relevance";

function grey(out: Float32Array, i: number, l: number) {
  out[i * 3] = l;
  out[i * 3 + 1] = l;
  out[i * 3 + 2] = l;
}

function categories(corpus: Corpus, palette: Palette, of: (i: number) => number, total: number): Float32Array {
  const colors = clusterColors(Math.min(total, 24), palette.dark);
  const out = new Float32Array(corpus.count * 3);
  for (let i = 0; i < corpus.count; i++) out.set(colors[of(i) % colors.length]!, i * 3);
  return out;
}

const TIER_LIGHTNESS = { dark: [0, 0.5, 0.66, 0.82, 1], light: [0, 0.56, 0.4, 0.24, 0.04] };

export function tints(kind: ColorBy, corpus: Corpus, palette: Palette, tiers: Uint8Array | null): Float32Array | null {
  const { documents, sources, count, reading, lengths } = corpus;
  if (kind === "document") return categories(corpus, palette, (i) => documents[i]!, lengths.length);
  if (kind === "source") return categories(corpus, palette, (i) => sources.ofDocument[documents[i]!] ?? 0, sources.keys.length);
  if (kind === "order") {
    const out = new Float32Array(count * 3);
    for (let d = 0; d < lengths.length; d++) {
      const length = lengths[d]!;
      for (let k = 0; k < length; k++) {
        const t = length > 1 ? k / (length - 1) : 0.5;
        grey(out, reading.order[reading.offsets[d]! + k]!, palette.dark ? 0.3 + 0.62 * t : 0.72 - 0.62 * t);
      }
    }
    return out;
  }
  if (kind === "relevance" && tiers) {
    const steps = palette.dark ? TIER_LIGHTNESS.dark : TIER_LIGHTNESS.light;
    const out = new Float32Array(count * 3);
    for (let i = 0; i < count; i++) {
      if (tiers[i] === TIER.none) out.set(palette.faint, i * 3);
      else grey(out, i, steps[tiers[i]!]!);
    }
    return out;
  }
  return null;
}

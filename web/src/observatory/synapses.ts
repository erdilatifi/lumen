import { useMemo } from "react";
import { adjacency, nearestPairs } from "./geometry";
import type { Styling } from "./model";

const SYNAPSE_RADIUS = 0.1;
const SYNAPSE_K = 3;
const VISIBLE = 0.2;
const STRAND_BUDGET = 8000;

export function withinBudget(pairs: number[], budget: number): Uint32Array {
  const strands = pairs.length / 2;
  if (strands <= budget) return Uint32Array.from(pairs);
  const out = new Uint32Array(budget * 2);
  for (let s = 0; s < budget; s++) {
    const e = Math.floor((s * strands) / budget);
    out[s * 2] = pairs[e * 2]!;
    out[s * 2 + 1] = pairs[e * 2 + 1]!;
  }
  return out;
}

export function useSynapses(positions: Float32Array, styling: Styling) {
  return useMemo(() => {
    const all = nearestPairs(positions, SYNAPSE_K, SYNAPSE_RADIUS);
    const kept: number[] = [];
    for (let e = 0; e < all.length; e += 2) {
      const a = all[e]!;
      const b = all[e + 1]!;
      if ((styling.alphas[a] ?? 0) > VISIBLE && (styling.alphas[b] ?? 0) > VISIBLE) kept.push(a, b);
    }
    const pairs = withinBudget(kept, STRAND_BUDGET);
    return { pairs, edges: adjacency(pairs, positions.length / 3) };
  }, [positions, styling]);
}

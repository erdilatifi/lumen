import { useMemo } from "react";
import { adjacency, nearestPairs } from "./geometry";
import type { Styling } from "./model";

const SYNAPSE_RADIUS = 0.1;
const SYNAPSE_K = 3;
const VISIBLE = 0.2;

export function useSynapses(positions: Float32Array, styling: Styling) {
  return useMemo(() => {
    const all = nearestPairs(positions, SYNAPSE_K, SYNAPSE_RADIUS);
    const kept: number[] = [];
    for (let e = 0; e < all.length; e += 2) {
      const a = all[e]!;
      const b = all[e + 1]!;
      if ((styling.alphas[a] ?? 0) > VISIBLE && (styling.alphas[b] ?? 0) > VISIBLE) kept.push(a, b);
    }
    const pairs = Uint32Array.from(kept);
    return { pairs, edges: adjacency(pairs, positions.length / 3) };
  }, [positions, styling]);
}

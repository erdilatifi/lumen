import { describe, expect, it } from "vitest";
import type { ProjectionMeta } from "@/api/types";
import type { EvalMap } from "./model";
import { adjacency, dendrite, nearestPairs, skylinePillars } from "./geometry";

const pairsOf = (flat: Uint32Array) => Array.from({ length: flat.length / 2 }, (_, i) => [flat[i * 2], flat[i * 2 + 1]].sort().join("-")).sort();

describe("nearestPairs", () => {
  const positions = new Float32Array([0, 0, 0, 0.1, 0, 0, 0.25, 0, 0, 5, 5, 5]);

  it("links each point to its nearest neighbour once", () => {
    expect(pairsOf(nearestPairs(positions, 1, 0.5))).toEqual(["0-1", "1-2"]);
  });

  it("leaves isolated points unlinked", () => {
    const pairs = nearestPairs(positions, 2, 0.5);
    expect([...pairs]).not.toContain(3);
    expect(pairsOf(pairs)).toEqual(["0-1", "0-2", "1-2"]);
  });
});

describe("skylinePillars", () => {
  it("gives each cluster its miss rate over gold chunks", () => {
    const map: EvalMap = {
      outcomes: new Map(),
      counts: { found: 3, partial: 1, missed: 2 },
      cases: 4,
      byCluster: new Map([
        [0, { found: 3, partial: 1, missed: 0 }],
        [1, { found: 0, partial: 0, missed: 2 }],
      ]),
    };
    const meta = {
      bounds: [0, 0, 0, 1, 1, 1],
      clusters: [
        { id: 0, label: "ownership", centroid: [0, 0, 0], size: 10, terms: [] },
        { id: 1, label: "macros", centroid: [1, 1, 1], size: 5, terms: [] },
      ],
    } as unknown as ProjectionMeta;
    const pillars = skylinePillars(map, meta);
    expect(pillars.map((p) => [p.label, p.missRate, p.total])).toEqual([
      ["ownership", 0, 4],
      ["macros", 1, 2],
    ]);
    expect(pillars[1]!.base).toEqual([1, 1]);
  });
});

describe("dendrite", () => {
  it("starts and ends on its cells and bows away from the straight line", () => {
    const positions = new Float32Array([0, 0, 0, 1, 0, 0]);
    const out = new Float32Array(3);
    dendrite(positions, 0, 1, 0.3, 0, out);
    expect([...out]).toEqual([0, 0, 0]);
    dendrite(positions, 0, 1, 0.3, 1, out);
    expect([...out]).toEqual([1, 0, 0]);
    dendrite(positions, 0, 1, 0.3, 0.5, out);
    expect(out[0]).toBeCloseTo(0.5);
    expect(Math.hypot(out[1]!, out[2]!)).toBeGreaterThan(0.1);
  });
});

describe("adjacency", () => {
  it("lists the edges touching each node", () => {
    expect(adjacency(new Uint32Array([0, 1, 1, 2]), 4)).toEqual([[0], [0, 1], [1], []]);
  });
});

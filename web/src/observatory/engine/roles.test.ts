import { describe, expect, it } from "vitest";
import type { Hit, Source } from "@/api/types";
import type { Located } from "../model";
import { chunkTags, emptyLayer, NORMAL, ORBIT_INNER, ORBIT_SPAN, orbitRadius, orbitSlot, queryLayer, verdictsByPoint, type Vec3 } from "./roles";

const hit = (id: string, patch: Partial<Hit>) =>
  ({ chunk: { id }, dense_rank: null, keyword_rank: null, fused_rank: 0, rank: 0, in_context: false, fused_score: 0.5, ...patch }) as unknown as Hit;

const located: Located[] = [
  { index: 4, hit: hit("a", { dense_rank: 0, fused_rank: 1, rank: 0, in_context: true }) },
  { index: 1, hit: hit("b", { keyword_rank: 0, fused_rank: 0, rank: 2 }) },
  { index: 2, hit: hit("c", { dense_rank: 1, keyword_rank: 1, fused_rank: 2, rank: 1, in_context: true }) },
];

const tags = chunkTags([{ tag: "S1", chunk_ids: ["a"] }, { tag: "S2", chunk_ids: ["b", "c"] }] as Source[]);

describe("orbit", () => {
  it("runs from the inner ring to the outer ring by rank", () => {
    expect(orbitRadius(0, 5)).toBe(ORBIT_INNER);
    expect(orbitRadius(4, 5)).toBeCloseTo(ORBIT_INNER + ORBIT_SPAN);
    expect(orbitRadius(9, 5)).toBeCloseTo(ORBIT_INNER + ORBIT_SPAN);
    expect(orbitRadius(0, 1)).toBe(ORBIT_INNER);
  });

  it("places each slot on its ring in the orbit plane", () => {
    const anchor: Vec3 = [0.2, -0.1, 0.3];
    const out = new Float32Array(3);
    for (let rank = 0; rank < 6; rank++) {
      orbitSlot(anchor, rank, 6, out, 0);
      const d = [out[0]! - anchor[0], out[1]! - anchor[1], out[2]! - anchor[2]];
      const lift = d[0]! * NORMAL[0] + d[1]! * NORMAL[1] + d[2]! * NORMAL[2];
      const planar = Math.hypot(d[0]! - lift * NORMAL[0], d[1]! - lift * NORMAL[1], d[2]! - lift * NORMAL[2]);
      expect(planar).toBeCloseTo(orbitRadius(rank, 6), 5);
      expect(Math.abs(lift)).toBeLessThanOrEqual(0.025 + 1e-6);
    }
  });
});

describe("verdicts", () => {
  it("maps chunk ids to source tags", () => {
    expect(tags.get("c")).toBe("S2");
    expect(tags.get("z")).toBeUndefined();
  });

  it("keeps the worst verdict and when it was first and finally judged", () => {
    const v = verdictsByPoint(located, tags, [
      { at: 5, tags: ["S2"], verdict: "partial" },
      { at: 3, tags: ["S1", "S2"], verdict: "supported" },
      { at: 7, tags: ["S2"], verdict: "supported" },
    ]);
    expect(v.get(4)).toEqual({ code: 1, first: 3, final: 3, start: 1 });
    expect(v.get(1)).toEqual({ code: 2, first: 3, final: 5, start: 1 });
    expect(v.get(2)).toEqual({ code: 2, first: 3, final: 5, start: 1 });
  });

  it("ignores tags no located chunk carries", () => {
    expect(verdictsByPoint(located, tags, [{ at: 1, tags: ["S9"], verdict: "unsupported" }]).size).toBe(0);
  });
});

describe("query layer", () => {
  const layer = queryLayer(6, located, [0, 0, 0], tags, [{ at: 2, tags: ["S2"], verdict: "unsupported" }]);
  const role = (i: number) => Array.from(layer.role.subarray(i * 4, i * 4 + 4));

  it("normalises dense, keyword and fused ranks and flags packed chunks", () => {
    expect(role(4)).toEqual([0, -1, 0.5, 1]);
    expect(role(1)).toEqual([-1, 0, 0, 0]);
    expect(role(2)).toEqual([1, 1, 1, 1]);
  });

  it("leaves chunks that were not retrieved out of every role", () => {
    expect(role(0)).toEqual([-1, -1, -1, 0]);
    expect(layer.members).toEqual([4, 1, 2]);
  });

  it("orders the fused orbit by fused rank and the final orbit by rerank", () => {
    const radius = (buf: Float32Array, i: number) => Math.hypot(buf[i * 3]!, buf[i * 3 + 1]!, buf[i * 3 + 2]!);
    expect(radius(layer.orbitA, 1)).toBeLessThan(radius(layer.orbitA, 4));
    expect(radius(layer.orbitB, 4)).toBeLessThan(radius(layer.orbitB, 2));
    expect(radius(layer.orbitB, 2)).toBeLessThan(radius(layer.orbitB, 1));
  });

  it("writes the worst verdict, when it was first and finally judged, and the first verdict per cited chunk", () => {
    expect(Array.from(layer.verdict.subarray(4, 8))).toEqual([3, 2, 2, 3]);
    expect(Array.from(layer.verdict.subarray(16, 20))).toEqual([0, 0, 0, 0]);
  });

  it("starts empty with no members", () => {
    const e = emptyLayer(3);
    expect(e.members).toEqual([]);
    expect(Array.from(e.role)).toEqual([-1, -1, -1, 0, -1, -1, -1, 0, -1, -1, -1, 0]);
  });
});

import { describe, expect, it } from "vitest";
import type { CaseRow, EvalCase, Hit, ProjectionMeta } from "@/api/types";
import { decodeProjection } from "@/lib/projection";
import { encode } from "@/test/projection";
import { alignByRange, alignPositions, crowding, evalMap, hexToRgb, locateHits, outcomeOf, provenance, replayLinks, replayStyle, type Palette } from "./model";

const palette: Palette = {
  dark: true,
  dense: [0, 1, 1],
  keyword: [1, 0.5, 0],
  fused: [1, 1, 1],
  supported: [0, 1, 0],
  partial: [1, 1, 0],
  unsupported: [1, 0, 0],
  faint: [0.4, 0.4, 0.4],
  clusters: [[0.5, 0.5, 0.5]],
};

const projection = decodeProjection(
  encode([
    { pk: 1, xyz: [0, 0, 0], doc: 0, cluster: 0, start: 0, end: 100 },
    { pk: 2, xyz: [0.5, 0.5, 0.5], doc: 0, cluster: 0, start: 100, end: 200 },
    { pk: 3, xyz: [1, 1, 1], doc: 1, cluster: 1, start: 0, end: 50 },
  ]),
  [0, 0, 0, 1, 1, 1],
);

const hit = (pk: number, dense: number | null, keyword: number | null, rank: number, packed: boolean) =>
  ({ pk, dense_rank: dense, keyword_rank: keyword, rank, in_context: packed, fused_score: 1, dense_score: 0.8 }) as unknown as Hit;

describe("replay", () => {
  const hits = [hit(1, 0, null, 0, true), hit(3, null, 0, 1, false), hit(99, 1, 1, 2, true)];
  const located = locateHits(hits, new Map([[1, 0], [2, 1], [3, 2]]));

  it("drops hits whose chunk is not in the projection", () => {
    expect(located.map((l) => l.index)).toEqual([0, 2]);
  });

  it("classifies provenance", () => {
    expect(hits.map(provenance)).toEqual(["dense", "keyword", "both"]);
  });

  it("reveals dense hits before keyword hits", () => {
    const dense = replayStyle(projection, palette, located, 1);
    expect(dense.alphas[0]).toBe(1);
    expect(dense.alphas[2]).toBeLessThan(0.2);
    const keyword = replayStyle(projection, palette, located, 2);
    expect(keyword.alphas[2]).toBe(1);
    expect([...keyword.colors.slice(6, 9)]).toEqual([1, 0.5, 0]);
  });

  it("links only packed hits at the final stage", () => {
    expect(replayLinks(located, 3, palette)).toHaveLength(2);
    expect(replayLinks(located, 4, palette).map((l) => l.to)).toEqual([0]);
  });
});

describe("eval overlay", () => {
  const meta = { documents: [{ id: "a" }, { id: "b" }] } as unknown as ProjectionMeta;
  const cases = [
    { id: "found", gold_spans: [{ document_id: "a", start: 20, end: 40 }] },
    { id: "missed", gold_spans: [{ document_id: "a", start: 150, end: 160 }, { document_id: "b", start: 10, end: 20 }] },
    { id: "unscored", gold_spans: [{ document_id: "b", start: 0, end: 5 }] },
  ] as unknown as EvalCase[];
  const rows = [
    { case_id: "found", recall_at_budget: 1 },
    { case_id: "missed", recall_at_budget: 0 },
  ] as CaseRow[];

  it("maps gold spans onto overlapping chunks only", () => {
    const map = evalMap(projection, meta, cases, rows);
    expect(map.cases).toBe(2);
    expect(map.outcomes.get(0)).toBe("found");
    expect(map.outcomes.get(1)).toBe("missed");
    expect(map.outcomes.get(2)).toBe("missed");
    expect(map.counts).toEqual({ found: 1, partial: 0, missed: 2 });
  });

  it("buckets recall into outcomes", () => {
    expect([undefined, 0, 0.3, 0.5, 1].map(outcomeOf)).toEqual(["missed", "missed", "partial", "found", "found"]);
  });
});

describe("morph", () => {
  it("aligns a second layout by chunk pk, not by position in the buffer", () => {
    const other = decodeProjection(
      encode([
        { pk: 3, xyz: [0, 0, 0], doc: 1, cluster: 0, start: 0, end: 50 },
        { pk: 1, xyz: [1, 1, 1], doc: 0, cluster: 0, start: 0, end: 100 },
      ]),
      [0, 0, 0, 1, 1, 1],
    );
    const aligned = alignPositions(projection, other);
    expect([...aligned.slice(0, 3)]).toEqual([1, 1, 1]);
    expect([...aligned.slice(3, 6)]).toEqual([...projection.positions.slice(3, 6)]);
    expect([...aligned.slice(6, 9)]).toEqual([-1, -1, -1]);
  });

  it("aligns another index by document and character range", () => {
    const tuned = decodeProjection(
      encode([
        { pk: 10, xyz: [1, 0, 0], doc: 1, cluster: 0, start: 0, end: 60 },
        { pk: 11, xyz: [0, 1, 0], doc: 1, cluster: 0, start: 60, end: 200 },
        { pk: 12, xyz: [0, 0, 1], doc: 0, cluster: 0, start: 0, end: 50 },
      ]),
      [0, 0, 0, 1, 1, 1],
    );
    const { positions, matched } = alignByRange(projection, ["a", "b"], tuned, ["b", "a"]);
    expect(matched).toBe(3);
    expect([...positions]).toEqual([1, -1, -1, -1, 1, -1, -1, -1, 1]);
  });

  it("keeps chunks of documents the other index lacks where they are", () => {
    const tuned = decodeProjection(encode([{ pk: 10, xyz: [1, 1, 1], doc: 0, cluster: 0, start: 0, end: 200 }]), [0, 0, 0, 1, 1, 1]);
    const { positions, matched } = alignByRange(projection, ["a", "b"], tuned, ["a"]);
    expect(matched).toBe(2);
    expect([...positions.slice(6, 9)]).toEqual([...projection.positions.slice(6, 9)]);
  });
});

it("parses theme colours", () => {
  expect(hexToRgb("#ff0000")).toEqual([1, 0, 0]);
  expect(hexToRgb(" #0f0")).toEqual([0, 1, 0]);
});

it("thins points where the field is crowded and keeps sparse ones at full strength", () => {
  const positions = new Float32Array(3 * 2001);
  for (let i = 1; i <= 2000; i++) positions.set([0.01 * (i % 7), 0.01 * (i % 5), 0.01 * (i % 3)], i * 3);
  positions.set([1, 1, 1], 0);
  const crowd = crowding(positions);
  expect(crowd[0]).toBe(1);
  expect(crowd[1]).toBeLessThan(0.05);
  expect(Math.min(...crowd)).toBeGreaterThan(0);
});

import { describe, expect, it } from "vitest";
import { encode } from "@/test/projection";
import { decodeProjection, indexOfPk, weightedCentre } from "./projection";

describe("decodeProjection", () => {
  const buffer = encode([
    { pk: 7, xyz: [0, 0, 0], doc: 0, cluster: 1, start: 0, end: 40 },
    { pk: 9, xyz: [1, 1, 1], doc: 2, cluster: 0, start: 40, end: 95 },
  ]);

  it("reads every column and centres positions in [-1, 1]", () => {
    const p = decodeProjection(buffer, [0, 0, 0, 1, 1, 1]);
    expect(p.count).toBe(2);
    expect([...p.pks]).toEqual([7, 9]);
    expect([...p.positions]).toEqual([-1, -1, -1, 1, 1, 1]);
    expect([...p.documents]).toEqual([0, 2]);
    expect([...p.clusters]).toEqual([1, 0]);
    expect([...p.starts]).toEqual([0, 40]);
    expect([...p.ends]).toEqual([40, 95]);
  });

  it("keeps aspect ratio when one axis is narrower", () => {
    const p = decodeProjection(buffer, [0, 0, 0, 2, 1, 1]);
    expect(p.positions[0]).toBeCloseTo(-1);
    expect(p.positions[1]).toBeCloseTo(-0.5);
  });

  it("rejects other formats", () => {
    const old = buffer.slice(0);
    new DataView(old).setUint8(3, "1".charCodeAt(0));
    expect(() => decodeProjection(old, [0, 0, 0, 1, 1, 1])).toThrow(/LMN1/);
  });

  it("maps pks to indices and weights centres", () => {
    const p = decodeProjection(buffer, [0, 0, 0, 1, 1, 1]);
    expect(indexOfPk(p).get(9)).toBe(1);
    expect(weightedCentre(p, [{ index: 0, weight: 1 }, { index: 1, weight: 3 }])).toEqual([0.5, 0.5, 0.5]);
  });
});

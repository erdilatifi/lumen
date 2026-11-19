import { describe, expect, it } from "vitest";
import { placeLabels } from "./labels";

const collide = (a: { x0: number; y0: number; x1: number; y1: number }, b: typeof a) =>
  a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;

describe("placeLabels", () => {
  it("never draws two labels over each other or over a point", () => {
    const anchors = [
      { id: "a", x: 100, y: 100, text: "convex a0.48 d40 f15 t2000" },
      { id: "b", x: 104, y: 106, text: "convex a0.50 d30 f15 t2000" },
      { id: "c", x: 98, y: 112, text: "rrf k10 w1.25 d30 f15" },
      { id: "d", x: 300, y: 50, text: "baseline" },
    ];
    const placed = placeLabels(anchors, 640, 320);
    for (const [i, p] of placed.entries()) {
      for (const q of placed.slice(i + 1)) expect(collide(p.box, q.box)).toBe(false);
      for (const a of anchors) expect(collide(p.box, { x0: a.x - 5, y0: a.y - 5, x1: a.x + 5, y1: a.y + 5 })).toBe(false);
    }
    expect(placed.map((p) => p.id)).toContain("d");
  });

  it("flips a label left when it would leave the chart", () => {
    const placed = placeLabels([{ id: "edge", x: 630, y: 100, text: "rrf k10 w1.00 d30" }], 640, 320);
    expect(placed).toMatchObject([{ anchor: "end" }]);
    expect(placed[0]?.box.x1).toBeLessThanOrEqual(640);
  });
});

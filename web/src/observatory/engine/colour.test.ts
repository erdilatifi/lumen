import { describe, expect, it } from "vitest";
import type { Hit } from "@/api/types";
import { decodeProjection } from "@/lib/projection";
import { encode } from "@/test/projection";
import type { Located, Palette, Rgb } from "../model";
import { baseStyle, documentShade, documentThread, scoreRamp } from "./colour";

const palette = (dark: boolean): Palette => ({
  dark,
  dense: [0, 0.5, 1],
  keyword: [1, 0.5, 0],
  fused: [1, 1, 1],
  supported: [0, 1, 0],
  partial: [1, 1, 0],
  unsupported: [1, 0, 0],
  faint: [0.4, 0.4, 0.4],
  clusters: [[0.9, 0.1, 0.1], [0.1, 0.9, 0.1]],
});

const projection = decodeProjection(
  encode([
    { pk: 1, xyz: [0, 0, 0], doc: 0, cluster: 0, start: 300, end: 400 },
    { pk: 2, xyz: [0.5, 0.5, 0.5], doc: 1, cluster: 1, start: 0, end: 50 },
    { pk: 3, xyz: [1, 1, 1], doc: 0, cluster: 1, start: 0, end: 100 },
  ]),
  [0, 0, 0, 1, 1, 1],
);

const at = (c: Float32Array, i: number): Rgb => [c[i * 3]!, c[i * 3 + 1]!, c[i * 3 + 2]!];
const close = (a: Rgb, b: Rgb) => a.forEach((v, k) => expect(v).toBeCloseTo(b[k]!, 5));
const hit = (score: number) => ({ fused_score: score }) as Hit;

describe("ramps", () => {
  it("runs the score ramp from faint through dense to ink", () => {
    close(scoreRamp(0, palette(true)), [0.4, 0.4, 0.4]);
    close(scoreRamp(0.6, palette(true)), [0, 0.5, 1]);
    close(scoreRamp(1, palette(true)), [1, 1, 1]);
    close(scoreRamp(1, palette(false)), [0, 0, 0]);
  });

  it("gives each document a stable shade between faint and ink", () => {
    const p = palette(true);
    close(documentShade(3, p), documentShade(3, p));
    for (let d = 0; d < 20; d++) {
      for (const v of documentShade(d, p)) {
        expect(v).toBeGreaterThanOrEqual(0.4);
        expect(v).toBeLessThanOrEqual(1);
      }
    }
  });
});

describe("base style", () => {
  it("tints by topic cluster and dims chunks outside the focused cluster", () => {
    const s = baseStyle(projection, palette(true), { colourBy: "topic", focus: 1, located: [], thread: [] });
    close(at(s.colors, 0), [0.9, 0.1, 0.1]);
    expect(s.alphas[0]).toBeCloseTo(0.1);
    expect(s.alphas[1]).toBeCloseTo(0.85);
    expect(s.sizes[0]).toBeLessThan(s.sizes[1]!);
  });

  it("threads the picked document in ink", () => {
    const s = baseStyle(projection, palette(false), { colourBy: "document", focus: null, located: [], thread: [2, 0] });
    close(at(s.colors, 0), [0, 0, 0]);
    expect(s.sizes[2]).toBe(1.5);
    expect(s.alphas[0]).toBe(1);
  });

  it("ramps retrieved chunks by fused score and fades the rest", () => {
    const located: Located[] = [{ index: 0, hit: hit(0.2) }, { index: 2, hit: hit(0.4) }];
    const s = baseStyle(projection, palette(true), { colourBy: "score", focus: null, located, thread: [] });
    close(at(s.colors, 2), [1, 1, 1]);
    expect(s.sizes[2]).toBeGreaterThan(s.sizes[0]!);
    expect(s.alphas[1]).toBeCloseTo(0.14);
  });

  it("leaves verdict colour to the shader and greys cited candidates", () => {
    const s = baseStyle(projection, palette(true), { colourBy: "verdict", focus: null, located: [{ index: 1, hit: hit(1) }], thread: [] });
    close(at(s.colors, 0), [0.4, 0.4, 0.4]);
    close(at(s.colors, 1), [0.64, 0.64, 0.64]);
  });
});

describe("document thread", () => {
  it("lists the document's chunks in reading order", () => {
    expect(documentThread(projection, 0)).toEqual([2, 0]);
    expect(documentThread(projection, null)).toEqual([]);
  });
});

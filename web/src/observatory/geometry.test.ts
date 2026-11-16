import { describe, expect, it } from "vitest";
import type { ProjectionMeta } from "@/api/types";
import type { EvalMap } from "./model";
import { cloudEnvelope, clusterCells, documentThreads, fibonacciSphere, skylinePillars } from "./geometry";

describe("documentThreads", () => {
  it("joins the chunks of each document in reading order and never crosses documents", () => {
    const documents = [1, 0, 1, 0, 1, 2];
    const starts = [200, 50, 0, 10, 100, 0];
    expect([...documentThreads(documents, starts)]).toEqual([3, 1, 2, 4, 4, 0]);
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

describe("fibonacciSphere", () => {
  it("spreads unit directions over both hemispheres", () => {
    const dirs = fibonacciSphere(64);
    for (let i = 0; i < 64; i++) expect(Math.hypot(dirs[i * 3]!, dirs[i * 3 + 1]!, dirs[i * 3 + 2]!)).toBeCloseTo(1, 5);
    expect(dirs[1]!).toBeGreaterThan(0.9);
    expect(dirs[63 * 3 + 1]!).toBeLessThan(-0.9);
  });
});

describe("cloudEnvelope", () => {
  it("bins each point by its direction from the centre of the cloud", () => {
    const positions = Float32Array.from([1, 0, 0, 3, 0, 0, 2, 1, 0, 2, -1, 0]);
    const directions = Float32Array.from([1, 0, 0, -1, 0, 0, 0, 1, 0, 0, -1, 0]);
    const env = cloudEnvelope(positions, directions, 1);
    expect(env.centre).toEqual([2, 0, 0]);
    expect([...env.bins]).toEqual([1, 0, 2, 3]);
    expect([...env.counts]).toEqual([1, 1, 1, 1]);
    expect(env.radius).toBeCloseTo(1);
  });
});

describe("clusterCells", () => {
  it("places each cluster at its mean with the root mean square spread as radius", () => {
    const positions = Float32Array.from([-1, 0, 0, 1, 0, 0, 5, 5, 5]);
    const cells = clusterCells(positions, [0, 0, 1]);
    expect(cells).toEqual([
      { id: 0, centre: [0, 0, 0], radius: 1, size: 2 },
      { id: 1, centre: [5, 5, 5], radius: 0, size: 1 },
    ]);
  });
});

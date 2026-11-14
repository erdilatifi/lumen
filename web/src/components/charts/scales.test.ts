import { describe, expect, it } from "vitest";
import type { CurvePoint, StageTimings } from "@/api/types";
import { nearestCurvePoint, niceTicks, stageBars, stageTotal } from "./scales";

const timings: StageTimings = { embed_ms: 12, dense_ms: 4, keyword_ms: 20, fusion_ms: 1, rerank_ms: 0, pack_ms: 2, first_token_ms: 300, generate_ms: 900, verify_ms: 80, total_ms: 940 };

describe("chart scales", () => {
  it("picks round tick steps inside the range", () => {
    expect(niceTicks(0, 1, 5)).toEqual([0, 0.2, 0.4, 0.6, 0.8, 1]);
    expect(niceTicks(0.43, 0.81, 5)).toEqual([0.5, 0.6, 0.7, 0.8]);
  });

  it("finds the curve point nearest a threshold", () => {
    const curve = [0.1, 0.4, 0.7].map((threshold) => ({ threshold, coverage: 1 - threshold, risk: threshold / 10 }) as CurvePoint);
    expect(nearestCurvePoint(curve, 0.5).threshold).toBe(0.4);
  });

  it("lays stages on the critical path with BM25 in parallel", () => {
    const bars = stageBars(timings);
    const at = (label: string) => bars.find((b) => b.label === label)!;
    expect(bars.map((b) => b.label)).toEqual(["Embed query", "Dense search", "BM25", "Fusion", "Pack", "First token", "Generate", "Verify (trails)"]);
    expect(at("Dense search").start).toBe(12);
    expect(at("Fusion").start).toBe(20);
    expect(at("Generate").start).toBe(23);
    expect(at("Verify (trails)").dashed).toBe(true);
    expect(stageTotal(timings, bars)).toBe(940);
  });

  it("includes rerank only when it ran", () => {
    expect(stageBars({ ...timings, rerank_ms: 30, generate_ms: 0, verify_ms: 0 }).map((b) => b.label)).toEqual(["Embed query", "Dense search", "BM25", "Fusion", "Rerank", "Pack"]);
  });
});

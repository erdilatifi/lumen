import { describe, expect, it } from "vitest";
import type { ClaimCheck, StageTimings } from "@/api/types";
import { FLOOR_S, GENERATE_S, liveTimeline, phaseAt, progress, RETRIEVAL_S, retrievalEnd, retrievalPhases, scaleFor, traceTimeline } from "./timeline";

const timings = (patch: Partial<StageTimings> = {}): StageTimings => ({
  embed_ms: 10,
  dense_ms: 5,
  keyword_ms: 3,
  fusion_ms: 1,
  rerank_ms: 0,
  pack_ms: 4,
  first_token_ms: 0,
  generate_ms: 0,
  verify_ms: 0,
  total_ms: 20,
  ...patch,
});

const claim = (end: number, verdict: ClaimCheck["verdict"], cited: string[] = ["S1"]) =>
  ({ sentence_index: 0, sentence: "", start: 0, end, cited, verdict, score: 0.5, evidence: [] }) as ClaimCheck;

describe("retrieval phases", () => {
  const t = timings();
  const p = retrievalPhases(t);

  it("scales the critical path to the retrieval window", () => {
    expect(scaleFor(t)).toBeCloseTo(RETRIEVAL_S / 20);
  });

  it("chains embed, dense, fusion and pack while BM25 runs alongside", () => {
    expect(p.probe!.start).toBe(0);
    expect(p.dense!.start).toBe(p.probe!.end);
    expect(p.keyword!.start).toBe(0);
    expect(p.fusion!.start).toBe(Math.max(p.dense!.end, p.keyword!.end));
    expect(p.pack!.start).toBe(p.fusion!.end);
    expect(retrievalEnd(p)).toBe(p.pack!.end);
  });

  it("gives every stage a visible floor and keeps its recorded latency", () => {
    for (const s of Object.values(p)) expect(s.end - s.start).toBeGreaterThanOrEqual(FLOOR_S);
    expect(p.dense!.ms).toBe(5);
  });

  it("leaves rerank out when it did not run and chains it when it did", () => {
    expect(p.rerank).toBeUndefined();
    const r = retrievalPhases(timings({ rerank_ms: 40 }));
    expect(r.rerank!.start).toBe(r.fusion!.end);
    expect(r.pack!.start).toBe(r.rerank!.end);
  });

  it("survives all-zero timings", () => {
    const z = retrievalPhases(timings({ embed_ms: 0, dense_ms: 0, keyword_ms: 0, fusion_ms: 0, pack_ms: 0 }));
    expect(retrievalEnd(z)).toBeCloseTo(FLOOR_S * 4);
  });
});

describe("trace timeline", () => {
  const answered = traceTimeline({
    timings: timings({ generate_ms: 900, first_token_ms: 200, verify_ms: 50 }),
    claims: [claim(100, "unsupported", ["S2"]), claim(50, "supported")],
    answer: "x".repeat(100),
    abstained: false,
  });
  const packed = retrievalEnd(answered.phases);

  it("streams generation after packing and orders claims by where they end", () => {
    expect(answered.phases.generate).toEqual({ start: packed, end: packed + GENERATE_S, ms: 900 });
    expect(answered.claims.map((c) => c.verdict)).toEqual(["supported", "unsupported"]);
    expect(answered.claims[0]!.at).toBeCloseTo(packed + 0.5 * GENERATE_S + 0.15);
    expect(answered.claims[1]!.tags).toEqual(["S2"]);
  });

  it("ends verification after the last claim settles", () => {
    expect(answered.phases.verify!.end).toBeCloseTo(Math.max(packed + GENERATE_S, answered.claims[1]!.at + 0.4));
    expect(answered.abstainAt).toBeNull();
    expect(answered.total).toBe(answered.phases.verify!.end);
  });

  it("abstains right after packing when retrieval was too weak", () => {
    const early = traceTimeline({ timings: timings(), claims: [claim(10, "supported")], abstained: true, abstain: { stage: "retrieval" } });
    expect(early.claims).toEqual([]);
    expect(early.abstainAt).toBeCloseTo(retrievalEnd(early.phases) + 0.3);
    expect(early.phases.generate).toBeUndefined();
  });

  it("abstains after verification when the answer was judged", () => {
    const late = traceTimeline({ timings: timings({ generate_ms: 500, verify_ms: 20 }), claims: [claim(10, "unsupported")], answer: "x".repeat(10), abstained: true, abstain: { stage: "verification" } });
    expect(late.claims).toHaveLength(1);
    expect(late.abstainAt).toBeCloseTo(late.phases.verify!.end + 0.2);
  });
});

describe("live timeline", () => {
  const t = timings({ generate_ms: 0 });
  const packed = retrievalEnd(retrievalPhases(t));

  it("keeps generation open until done and never places a claim before packing", () => {
    const streaming = liveTimeline(t, [{ at: 0.1, claim: claim(5, "partial") }], 9);
    expect(streaming.claims[0]!.at).toBeCloseTo(packed + 0.15);
    expect(streaming.phases.generate!.end).toBe(9);
    const done = liveTimeline({ ...t, generate_ms: 400 }, [{ at: 3, done: true }], 9);
    expect(done.phases.generate!.end).toBe(Math.max(3, packed + 0.2));
  });

  it("drops generation when nothing was generated", () => {
    expect(liveTimeline(t, [{ at: 3, done: true }], 9).phases.generate).toBeUndefined();
  });

  it("marks the abstain moment", () => {
    expect(liveTimeline(t, [{ at: 0.5, abstain: true }], 1).abstainAt).toBeCloseTo(packed + 0.2);
  });
});

describe("playhead", () => {
  const tl = traceTimeline({ timings: timings(), claims: [], abstained: false });

  it("clamps progress and handles missing or instant spans", () => {
    expect(progress(undefined, 5)).toBe(0);
    expect(progress({ start: 1, end: 3, ms: 0 }, 2)).toBe(0.5);
    expect(progress({ start: 1, end: 3, ms: 0 }, 9)).toBe(1);
    expect(progress({ start: 2, end: 2, ms: 0 }, 2)).toBe(1);
  });

  it("names the latest phase that has started", () => {
    expect(phaseAt(tl, -1)).toBeNull();
    expect(phaseAt(tl, 0)).toBe("keyword");
    expect(phaseAt(tl, tl.phases.fusion!.start)).toBe("fusion");
    expect(phaseAt(tl, tl.total)).toBe("done");
  });

  it("reports abstain once the clock passes it", () => {
    const ab = traceTimeline({ timings: timings(), claims: [], abstained: true, abstain: { stage: "retrieval" } });
    expect(phaseAt(ab, ab.abstainAt!)).toBe("abstain");
  });
});

import { describe, expect, it } from "vitest";
import type { ClaimCheck, EventOf } from "@/api/types";
import { sourceVerdicts } from "@/observatory/model";
import { phaseOf, stagesOf } from "./pipeline";
import type { AskState } from "./use-ask";

const base: AskState = { status: "idle", query: "", retrieval: null, answer: "", claims: {}, citations: {}, abstain: null, done: null, final: null, error: null, events: [] };
const timings = { total_ms: 12, first_token_ms: 300 };
const retrieval = { hits: [{}, {}, {}], sources: [{}, {}], timings } as unknown as EventOf<"retrieval">;
const claim = (verdict: ClaimCheck["verdict"], cited: string[]) => ({ verdict, cited }) as ClaimCheck;
const states = (s: AskState) => stagesOf(s).map((x) => x.state);

describe("pipeline", () => {
  it("walks the stages in order", () => {
    expect(phaseOf(base)).toBe("idle");
    expect(states({ ...base, status: "retrieving" })).toEqual(["active", "pending", "pending", "pending", "pending"]);
    expect(states({ ...base, status: "streaming", retrieval, answer: "A" })).toEqual(["done", "done", "active", "pending", "pending"]);
    const checking = { ...base, status: "streaming" as const, retrieval, answer: "A.", claims: { 0: claim("supported", ["S1"]) } };
    expect(states(checking)).toEqual(["done", "done", "done", "active", "pending"]);
    const done = { confidence: 0.8, timings } as unknown as EventOf<"done">;
    expect(states({ ...checking, status: "done", done })).toEqual(["done", "done", "done", "done", "done"]);
  });

  it("marks generation and verification skipped when retrieval is too weak to answer", () => {
    const abstain = { reason: "weak_retrieval" } as EventOf<"abstain">;
    const s = { ...base, status: "done" as const, retrieval, abstain };
    expect(phaseOf(s)).toBe("abstained");
    expect(states(s)).toEqual(["done", "done", "skipped", "skipped", "done"]);
  });

  it("calls a stream that stopped before its end interrupted", () => {
    expect(phaseOf({ ...base, status: "incomplete", retrieval, answer: "A" })).toBe("interrupted");
    expect(phaseOf({ ...base, status: "error", error: "boom" })).toBe("interrupted");
  });

  it("gives each source the best verdict among the sentences citing it", () => {
    const verdicts = sourceVerdicts([claim("unsupported", ["S1", "S2"]), claim("supported", ["S1"]), claim("partial", ["S2"])]);
    expect([...verdicts]).toEqual([
      ["S1", "supported"],
      ["S2", "partial"],
    ]);
  });
});

import { describe, expect, it } from "vitest";
import type { EventOf, TraceRecord } from "@/api/types";
import { eventsFromTrace } from "./backend";

const trace = (over: Partial<TraceRecord>): TraceRecord =>
  ({ id: "t", query: "q", kind: "answer", origin: "web", created_at: 0, abstained: false, answer: "Draft.", claims: [], hits: [], sources: [], timings: {}, ...over }) as TraceRecord;

const statusOf = (t: TraceRecord) => (eventsFromTrace(t).find((e) => e.type === "done") as EventOf<"done">).status;

describe("eventsFromTrace", () => {
  it("keeps a recorded status", () => {
    expect(statusOf(trace({ status: "failed" }))).toBe("failed");
  });

  it("derives a status for traces recorded before it existed", () => {
    expect(statusOf(trace({ abstained: true, abstain: { stage: "generation" } }))).toBe("abstained");
    expect(statusOf(trace({}))).toBe("provisional");
    const claim = { sentence_index: 0, sentence: "Draft.", start: 0, end: 6, cited: [], verdict: "supported", score: 1, evidence: [], unmatched: [] };
    expect(statusOf(trace({ claims: [claim as unknown as TraceRecord["claims"][number]] }))).toBe("verified");
  });
});

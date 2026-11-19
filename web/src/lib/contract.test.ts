import { describe, expect, it } from "vitest";
import type { RiskContract } from "@/api/types";
import { contractHeadline, recalibrationDue } from "./contract";

const base: RiskContract = {
  target_risk: 0.1,
  confidence: 0.95,
  cost_ratio: 5,
  threshold: null,
  bound: null,
  guarantee: "",
  assumption: "",
  failure: "",
  calibration_run: "m11-b",
  questions: 126,
  created_at: "2026-11-16T19:44:12Z",
  recalibrate_after_days: 30,
  recalibrate_corpus_change: 0.1,
};

describe("contractHeadline", () => {
  it("says when no guarantee is given", () => {
    expect(contractHeadline(base)).toBe("No guarantee at 10% wrong answers");
  });

  it("states the certified bound", () => {
    expect(contractHeadline({ ...base, threshold: 0.9, bound: 0.08 })).toBe("At most 10% of answers wrong, with 95% confidence");
  });
});

describe("recalibrationDue", () => {
  it("falls due after the allowed days", () => {
    const created = Date.parse(base.created_at);
    expect(recalibrationDue(base, created + 29 * 86_400_000).overdue).toBe(false);
    expect(recalibrationDue(base, created + 30 * 86_400_000).overdue).toBe(true);
  });
});

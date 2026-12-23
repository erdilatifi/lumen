import { describe, expect, it } from "vitest";
import { riskShare } from "./risk";

describe("riskShare", () => {
  it("says which questions the target risk is a share of", () => {
    expect(riskShare(undefined)).toBe("of all questions");
    expect(riskShare("marginal")).toBe("of all questions");
    expect(riskShare("selective")).toBe("of answered questions");
  });
});

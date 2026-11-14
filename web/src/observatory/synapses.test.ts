import { describe, expect, it } from "vitest";
import { withinBudget } from "./synapses";

describe("withinBudget", () => {
  it("keeps every strand under the budget", () => {
    expect(Array.from(withinBudget([0, 1, 1, 2, 2, 3], 3))).toEqual([0, 1, 1, 2, 2, 3]);
  });

  it("samples strands evenly over the budget", () => {
    const pairs = Array.from({ length: 10 }, (_, i) => [i, i + 100]).flat();
    expect(Array.from(withinBudget(pairs, 4))).toEqual([0, 100, 2, 102, 5, 105, 7, 107]);
  });
});

import { describe, expect, it } from "vitest";
import { labStart } from "./lab-start";

describe("labStart", () => {
  it("makes an eval set first when the collection has none", () => {
    expect(labStart("docs", [])).toEqual([
      "uv run lumen-lab testset --collection docs --name first",
      "uv run lumen-lab stage1 --collection docs --eval-set first --name baseline",
    ]);
  });

  it("scores the existing eval set", () => {
    expect(labStart("rust", [{ name: "rust-real-60" }])).toEqual(["uv run lumen-lab stage1 --collection rust --eval-set rust-real-60 --name baseline"]);
  });
});

import { describe, expect, it } from "vitest";
import { placeTip } from "./tip";

const tip = { width: 200, height: 60 };
const bounds = { width: 800, height: 500 };

describe("placeTip", () => {
  it("sits below and right of the pointer when there is room", () => {
    expect(placeTip(100, 100, tip, bounds)).toEqual({ left: 114, top: 114 });
  });

  it("flips left and up near the far edges", () => {
    expect(placeTip(760, 480, tip, bounds)).toEqual({ left: 546, top: 406 });
  });

  it("stays inside a viewport narrower than the tip", () => {
    expect(placeTip(50, 20, tip, { width: 180, height: 500 })).toEqual({ left: 8, top: 34 });
  });
});

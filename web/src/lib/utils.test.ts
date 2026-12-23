import { describe, expect, it } from "vitest";
import { fileSize } from "./utils";

describe("fileSize", () => {
  it.each([
    [0, "0 B"],
    [999, "999 B"],
    [1000, "1.0 KB"],
    [999_940, "999.9 KB"],
    [999_960, "1.0 MB"],
    [999_960_000, "1.0 GB"],
    [1_234_500_000_000, "1234.5 GB"],
  ])("shows %i bytes as %s", (bytes, shown) => {
    expect(fileSize(bytes)).toBe(shown);
  });
});

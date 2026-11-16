import { describe, expect, it } from "vitest";
import { NO_FOCUS, isFocused, litFocus, pinPoint, pinRegion } from "./focus";

const regionOf = (i: number) => [0, 0, 1, 1, 2][i] ?? null;

describe("focus", () => {
  it("pins a point and clears it on a second click or on empty space", () => {
    const pinned = pinPoint(NO_FOCUS, 3);
    expect(pinned).toEqual({ point: 3, region: null });
    expect(pinPoint(pinned, 3)).toEqual(NO_FOCUS);
    expect(pinPoint({ point: 3, region: 1 }, null)).toEqual(NO_FOCUS);
  });

  it("moves the pin to another point and keeps the pinned region", () => {
    expect(pinPoint({ point: 3, region: 2 }, 0)).toEqual({ point: 0, region: 2 });
  });

  it("toggles a region without touching the point", () => {
    const pinned = pinRegion({ point: 4, region: null }, 1);
    expect(pinned).toEqual({ point: 4, region: 1 });
    expect(pinRegion(pinned, 1)).toEqual({ point: 4, region: null });
  });

  it("reports whether anything is focused", () => {
    expect(isFocused(NO_FOCUS)).toBe(false);
    expect(isFocused({ point: null, region: 0 })).toBe(true);
  });

  it("lights the hovered point and its region when nothing is pinned", () => {
    expect(litFocus(NO_FOCUS, 2, regionOf)).toEqual({ point: 2, region: 1 });
    expect(litFocus(NO_FOCUS, null, regionOf)).toEqual(NO_FOCUS);
  });

  it("keeps the pinned region while hovering elsewhere", () => {
    expect(litFocus({ point: 0, region: null }, 4, regionOf)).toEqual({ point: 4, region: 0 });
    expect(litFocus({ point: null, region: 2 }, 1, regionOf)).toEqual({ point: 1, region: 2 });
    expect(litFocus({ point: 3, region: null }, null, regionOf)).toEqual({ point: 3, region: 1 });
  });
});

import { act, cleanup, fireEvent, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { REST_AFTER_MS, useAwake } from "@/observatory/awake";

const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

describe("Resting the map", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("rests once nothing happens and wakes with the next move, key or scroll", async () => {
    const { result } = renderHook(() => useAwake(false, "same"));
    expect(result.current).toBe(true);
    await wait(REST_AFTER_MS);
    expect(result.current).toBe(false);
    for (const wake of [() => fireEvent.pointerMove(window), () => fireEvent.keyDown(window), () => fireEvent.wheel(window)]) {
      wake();
      expect(result.current).toBe(true);
      await wait(REST_AFTER_MS);
      expect(result.current).toBe(false);
    }
  });

  it("stays awake while an answer is being written", async () => {
    const { result, rerender } = renderHook(({ busy }) => useAwake(busy, "same"), { initialProps: { busy: true } });
    await wait(REST_AFTER_MS * 3);
    expect(result.current).toBe(true);
    rerender({ busy: false });
    await wait(REST_AFTER_MS);
    expect(result.current).toBe(false);
  });

  it("wakes when the picture changes", async () => {
    const { result, rerender } = renderHook(({ picture }) => useAwake(false, picture), { initialProps: { picture: "a" } });
    await wait(REST_AFTER_MS);
    expect(result.current).toBe(false);
    rerender({ picture: "b" });
    expect(result.current).toBe(true);
  });
});

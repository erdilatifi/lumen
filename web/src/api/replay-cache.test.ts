import { afterEach, describe, expect, it, vi } from "vitest";
import { ReplayBackend, Unreachable } from "./backend";

describe("ReplayBackend cache", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("asks again after a failed request instead of keeping the failure", async () => {
    const fetcher = vi
      .fn()
      .mockRejectedValueOnce(new TypeError("offline"))
      .mockImplementation(async () => new Response(JSON.stringify({ collections: [] })));
    vi.stubGlobal("fetch", fetcher);
    const replay = new ReplayBackend("/replay");
    await expect(replay.collections()).rejects.toBeInstanceOf(Unreachable);
    await expect(replay.collections()).resolves.toEqual([]);
    await replay.collections();
    expect(fetcher).toHaveBeenCalledTimes(2);
  });
});

import { afterEach, describe, expect, it, vi } from "vitest";
import { LiveBackend } from "./backend";

const sent = () => {
  const fetch = vi.fn<typeof globalThis.fetch>(async () => new Response("[]", { headers: { "content-type": "application/json" } }));
  vi.stubGlobal("fetch", fetch);
  return () => fetch.mock.calls.map(([url, init]) => [url, (init?.headers as Record<string, string>).authorization]);
};

describe("the secret of a desktop start", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("is waited for and sent instead of a saved key", async () => {
    const calls = sent();
    let give!: (secret: string) => void;
    const secret = new Promise<string>((resolve) => (give = resolve));
    const asked = new LiveBackend("", "lmn_saved", secret).collections();
    await Promise.resolve();
    expect(calls()).toEqual([]);
    give("start-secret");
    await asked;
    expect(calls()).toEqual([["/v1/collections", "Bearer start-secret"]]);
  });

  it("is read from the window the desktop app prepares", async () => {
    const calls = sent();
    vi.stubGlobal("lumenStartSecret", Promise.resolve("start-secret"));
    vi.resetModules();
    const { backend } = await import("./backend-context");
    await backend().collections();
    expect(calls()).toEqual([["/v1/collections", "Bearer start-secret"]]);
  });
});

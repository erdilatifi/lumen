import { beforeEach, describe, expect, it, vi } from "vitest";

const load = async () => {
  vi.resetModules();
  return import("./app");
};

describe("in the desktop app", () => {
  beforeEach(() => {
    localStorage.clear();
    window.lumenStartSecret = Promise.resolve("secret");
    return () => {
      delete window.lumenStartSecret;
    };
  });

  it("shows every screen from the first start", async () => {
    const { useApp } = await load();
    expect(useApp.getState().developerTools).toBe(true);
  });

  it("shows them to someone who opened an earlier version", async () => {
    localStorage.setItem("lumen.app", JSON.stringify({ state: { collection: "docs", theme: "dark", developerTools: false }, version: 1 }));
    const { useApp } = await load();
    expect(useApp.getState()).toMatchObject({ collection: "docs", theme: "dark", developerTools: true });
  });

  it("keeps them hidden once switched off", async () => {
    const first = await load();
    first.useApp.getState().setDeveloperTools(false);
    const { useApp } = await load();
    expect(useApp.getState().developerTools).toBe(false);
  });

  it("leaves them hidden in a browser", async () => {
    delete window.lumenStartSecret;
    const { useApp } = await load();
    expect(useApp.getState().developerTools).toBe(false);
  });
});

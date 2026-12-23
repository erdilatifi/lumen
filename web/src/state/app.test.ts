import { beforeEach, describe, expect, it } from "vitest";
import { DEFAULT_THEME, applyTheme, migrateApp, useApp } from "./app";

describe("theme", () => {
  beforeEach(() => {
    localStorage.clear();
    useApp.setState({ theme: DEFAULT_THEME });
  });

  it("defaults to light", () => {
    expect(DEFAULT_THEME).toBe("light");
    expect(useApp.getState().theme).toBe("light");
  });

  it("toggles between light and dark", () => {
    useApp.getState().toggleTheme();
    expect(useApp.getState().theme).toBe("dark");
    useApp.getState().toggleTheme();
    expect(useApp.getState().theme).toBe("light");
  });

  it("moves stored themes from before the light default to light once", () => {
    expect(migrateApp({ collection: "docs", theme: "dark" }, 0)).toEqual({ collection: "docs", theme: "light", developerTools: false });
    expect(migrateApp({ collection: "docs", theme: "dark" }, 1)).toEqual({ collection: "docs", theme: "dark", developerTools: false });
    expect(migrateApp(undefined, 0)).toEqual({ collection: "rust", theme: "light", developerTools: false });
  });

  it("applies the theme class and colour scheme to the root", () => {
    const root = document.createElement("html");
    applyTheme("dark", root);
    expect(root.classList.contains("dark")).toBe(true);
    expect(root.style.colorScheme).toBe("dark");
    applyTheme("light", root);
    expect(root.classList.contains("dark")).toBe(false);
    expect(root.style.colorScheme).toBe("light");
  });
});

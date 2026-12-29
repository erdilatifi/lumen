import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { screens } from "@/components/screens";
import { TooltipProvider } from "@/components/ui/tooltip";
import { router } from "@/router";
import { useApp } from "@/state/app";

const everyday = ["Home", "Ask", "Knowledge", "Settings", "Projects", "Activity", "Memory"];
const developer = ["Observatory", "Lab", "Certify", "Review", "Share", "Documents", "Chat"];

const numbers = (nav: HTMLElement) => within(nav).getAllByText(/^(\d\d|A|H|M|C)$/).map((number) => number.textContent);

let app: typeof router;

const open = async (to: "/" | "/settings" | "/share") => {
  app = createRouter({ routeTree: router.routeTree, history: createMemoryHistory({ initialEntries: [to] }) });
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <TooltipProvider>
        <RouterProvider router={app} />
      </TooltipProvider>
    </QueryClientProvider>,
  );
  return screen.findByRole("navigation", { name: "Screens" });
};

const menu = (nav: HTMLElement) =>
  within(nav)
    .getAllByRole("link")
    .map((link) => link.getAttribute("aria-label"))
    .filter((label) => label !== "Lumen home");

const jump = async (key: string) => {
  await act(async () => {
    fireEvent.keyDown(window, { key: "g" });
    fireEvent.keyDown(window, { key });
  });
};

beforeAll(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  Element.prototype.scrollIntoView = () => {};
  HTMLCanvasElement.prototype.getContext = () => null;
  vi.stubGlobal("fetch", vi.fn(async () => new Response("null", { status: 404 })));
});

describe("Developer tools", { timeout: 20_000 }, () => {
  beforeEach(() => {
    localStorage.clear();
    useApp.setState(useApp.getInitialState(), true);
  });
  afterEach(cleanup);

  it("keeps the engineering screens out of the menu by default", async () => {
    expect(menu(await open("/"))).toEqual(everyday);
  });

  it("adds them to the menu once switched on in Settings", async () => {
    const nav = await open("/settings");
    const toggle = await screen.findByRole("switch", { name: "Developer tools" }, { timeout: 8000 });
    expect(toggle).not.toBeChecked();
    toggle.focus();
    expect(toggle).toHaveFocus();
    fireEvent.click(toggle);
    expect(toggle).toBeChecked();
    expect(menu(nav)).toEqual([...everyday, ...developer]);
  });

  it("gives every screen a shortcut of its own", () => {
    expect(new Set(screens.map((s) => s.key)).size).toBe(screens.length);
  });

  it("numbers the menu without gaps and never renumbers a screen", async () => {
    const nav = await open("/settings");
    await screen.findByRole("switch", { name: "Developer tools" }, { timeout: 8000 });
    expect(numbers(nav)).toEqual(["H", "01", "02", "03", "04", "A", "M"]);
    expect(screen.getAllByRole("banner")[0]).toHaveTextContent("03 · Settings");
    await jump("2");
    expect(app.state.location.pathname).toBe("/knowledge");
    act(() => useApp.getState().setDeveloperTools(true));
    expect(numbers(nav)).toEqual(["H", "01", "02", "03", "04", "A", "M", "05", "06", "07", "08", "09", "10", "C"]);
    await jump("5");
    expect(app.state.location.pathname).toBe("/observatory");
    await jump("0");
    expect(app.state.location.pathname).toBe("/corpus");
    expect(screen.getAllByRole("banner")[0]).toHaveTextContent("10 · Documents");
    await jump("c");
    expect(app.state.location.pathname).toBe("/chat");
    expect(screen.getAllByRole("banner")[0]).toHaveTextContent("C · Chat");
    await jump("h");
    expect(app.state.location.pathname).toBe("/");
    expect(screen.getAllByRole("banner")[0]).toHaveTextContent("H · Home");
    await jump("m");
    expect(app.state.location.pathname).toBe("/memory");
  });

  describe("frame counter", () => {
    let queued: FrameRequestCallback[] = [];
    beforeEach(() => {
      queued = [];
      const frames = vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => queued.push(callback));
      return () => {
        frames.mockRestore();
        delete window.lumenStartSecret;
      };
    });
    const draw = () =>
      act(async () => {
        for (let round = 0; round < 5; round++) {
          const due = queued;
          queued = [];
          due.forEach((callback) => callback(performance.now()));
        }
      });
    const openShare = async () => {
      await open("/share");
      await screen.findByRole("heading", { name: "Share" }, { timeout: 8000 });
      await draw();
    };

    it("redraws with every frame only while switched on", async () => {
      await openShare();
      expect(queued).toHaveLength(0);
      act(() => useApp.getState().setDeveloperTools(true));
      await draw();
      expect(queued).not.toHaveLength(0);
    });

    it("never redraws with every frame in the desktop app", async () => {
      window.lumenStartSecret = Promise.resolve("secret");
      act(() => useApp.getState().setDeveloperTools(true));
      await openShare();
      expect(queued).toHaveLength(0);
      expect(screen.queryByTitle("Measured frame time of this page")).toBeNull();
    });
  });

  it("holds the connection badge still while connected", async () => {
    vi.mocked(fetch).mockImplementation(async (url) => new Response("null", { status: String(url).endsWith("/health") ? 200 : 404 }));
    await open("/share");
    const badge = await screen.findByRole("button", { name: "live" });
    expect(badge.querySelectorAll('[class*="animate-"]')).toHaveLength(0);
    vi.mocked(fetch).mockImplementation(async () => new Response("null", { status: 404 }));
  });

  it("remembers the choice on the device", async () => {
    useApp.getState().setDeveloperTools(true);
    const saved = localStorage.getItem("lumen.app")!;
    useApp.setState(useApp.getInitialState(), true);
    localStorage.setItem("lumen.app", saved);
    await useApp.persist.rehydrate();
    expect(useApp.getState().developerTools).toBe(true);
  });

  it("still opens an engineering screen by its address while switched off", async () => {
    const nav = await open("/share");
    expect(await screen.findByRole("heading", { name: "Share" }, { timeout: 8000 })).toBeInTheDocument();
    expect(menu(nav)).toEqual(everyday);
  });

  it("gives the jump keys of the engineering screens only while switched on", async () => {
    await open("/");
    await jump("9");
    expect(app.state.location.pathname).toBe("/");
    act(() => useApp.getState().setDeveloperTools(true));
    await jump("9");
    expect(app.state.location.pathname).toBe("/share");
  });

  it("lists the engineering screens and traces in the command palette only while switched on", async () => {
    await open("/");
    act(() => useApp.getState().setPaletteOpen(true));
    const listed = () => {
      const palette = screen.getByRole("dialog");
      return developer.filter((label) => within(palette).queryByRole("option", { name: new RegExp(`^${label}`) }));
    };
    expect(listed()).toEqual([]);
    expect(screen.queryByText("Recent traces")).toBeNull();
    act(() => useApp.getState().setDeveloperTools(true));
    expect(listed()).toEqual(developer);
    expect(screen.getByText("Recent traces")).toBeInTheDocument();
  });
});

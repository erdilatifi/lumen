import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { privacyLabel } from "@/lib/project";
import { STATE_LABEL } from "@/lib/standing";
import HelpScreen from "./help";

const location = { hash: "" };
vi.mock("@tanstack/react-router", () => ({ useLocation: ({ select }: { select: (at: typeof location) => string }) => select(location) }));

const help = {
  version: "1.2.3",
  channel: "stable",
  data_folder: "/home/ana/lumen",
  has_log_files: true,
  parts: [{ name: "Search index", bytes: 2_500_000 }],
  checks: [{ name: "verifier", status: "fail", summary: "The answer checker is not downloaded.", fix: "lumen pull checker" }],
  crashes: [{ file: "1-lumen.txt", at_ms: 0, text: "what: panic at src/a.rs:1" }],
};

describe("HelpScreen", () => {
  afterEach(() => {
    location.hash = "";
    cleanup();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("shows space, checks and crash files, and saves a copy of a crash file", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response(JSON.stringify(help))));
    const saved: Blob[] = [];
    URL.createObjectURL = vi.fn((blob: Blob) => (saved.push(blob), "blob:crash"));
    URL.revokeObjectURL = vi.fn();
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
    render(
      <QueryClientProvider client={new QueryClient()}>
        <HelpScreen />
      </QueryClientProvider>,
    );
    expect(await screen.findByText("2.5 MB", {}, { timeout: 8000 })).toBeTruthy();
    expect(screen.getByText("lumen pull checker")).toBeTruthy();
    expect(screen.getByText("problem")).toBeTruthy();
    expect(screen.getByText("what: panic at src/a.rs:1")).toBeTruthy();
    fireEvent.click(screen.getByText("Save a copy"));
    expect(click).toHaveBeenCalledOnce();
    expect(saved.map((blob) => blob.size)).toEqual(["what: panic at src/a.rs:1".length]);
  });

  it("answers common questions without a server and opens the one a screen asked for", () => {
    vi.stubGlobal("fetch", vi.fn(async () => { throw new Error("offline"); }));
    location.hash = "not-found";
    const { container } = render(
      <QueryClientProvider client={new QueryClient()}>
        <HelpScreen />
      </QueryClientProvider>,
    );
    const questions = [...container.querySelectorAll("details")];
    expect(questions.map((question) => question.id)).toEqual(["connect", "marks", "not-found", "models", "data", "backup"]);
    expect(questions.filter((question) => question.open).map((question) => question.id)).toEqual(["not-found"]);
  });

  it("explains every mark and privacy setting by the name the screens use", () => {
    vi.stubGlobal("fetch", vi.fn(async () => { throw new Error("offline"); }));
    const { container } = render(
      <QueryClientProvider client={new QueryClient()}>
        <HelpScreen />
      </QueryClientProvider>,
    );
    const marks = container.querySelector("#marks")?.textContent;
    const shaken = Object.entries(STATE_LABEL).filter(([state]) => state !== "live");
    for (const [, label] of shaken) expect(marks).toContain(`“${label}”`);
    expect(marks).toContain("“stale”");
    expect(container.querySelector("#models")?.textContent).toContain(`“${privacyLabel("remote_allowed")}”`);
    expect(container.querySelector("#backup")?.textContent).toContain("Replace my data");
  });
});

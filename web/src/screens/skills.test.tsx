import { QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { setApiKey } from "@/api/backend-context";
import { createClient } from "@/api/client";
import type { SkillsView, SkillView } from "@/api/types";
import { TooltipProvider } from "@/components/ui/tooltip";
import { router } from "@/router";
import { useApp } from "@/state/app";

const slow = { timeout: 8000 };
const skill = (name: string, standing: SkillView["standing"]): SkillView => ({
  name,
  description: `What ${name} does`,
  instructions: `Steps of ${name}`,
  files: ["notes.md"],
  leaves_out_git: false,
  digest: `digest-${name}`,
  standing,
});

let view: SkillsView;
let sent: { method: string; path: string; body?: unknown }[] = [];
let refuse: string | null = null;

const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

async function answer(url: string, init?: RequestInit) {
  const method = init?.method ?? "GET";
  const [path, query] = url.split("?") as [string, string?];
  if (!path.startsWith("/v1/skills")) return json([]);
  if (path === "/v1/skills") return json(view);
  if (path.endsWith("/file")) return json({ text: `text of ${new URLSearchParams(query).get("path")}` });
  sent.push({ method, path, ...(init?.body ? { body: JSON.parse(String(init.body)) } : {}) });
  if (refuse) return json({ title: "Conflict", detail: refuse }, 409);
  return new Response(null, { status: 204 });
}

const open = async () => {
  const app = createRouter({ routeTree: router.routeTree, history: createMemoryHistory({ initialEntries: ["/skills"] }) });
  render(
    <QueryClientProvider client={createClient()}>
      <TooltipProvider>
        <RouterProvider router={app} />
      </TooltipProvider>
    </QueryClientProvider>,
  );
  await screen.findByRole("heading", { name: "Skills" }, slow);
};
const press = async (name: string) => fireEvent.click(await screen.findByRole("button", { name }, slow));

describe("skills screen", () => {
  beforeAll(async () => {
    await import("@/screens/skills");
  }, 60_000);

  beforeEach(() => {
    sent = [];
    refuse = null;
    view = {
      folder: "C:/lumen/skills",
      skills: [skill("letters", "new"), skill("tables", "changed"), skill("dates", "approved")],
      refused: [{ folder: "broken", reason: "it has no SKILL.md" }],
    };
    setApiKey("lmn_test");
    useApp.setState({ needsKey: false });
    vi.stubGlobal("fetch", vi.fn(answer));
  });

  afterEach(() => {
    cleanup();
    setApiKey("");
    vi.unstubAllGlobals();
  });

  it("says how each skill stands and why a folder was refused", async () => {
    await open();
    expect(await screen.findByText("changed since you approved", undefined, slow)).toBeTruthy();
    expect(screen.getByText("not approved")).toBeTruthy();
    expect(screen.getByText("approved")).toBeTruthy();
    expect(screen.getByText("broken")).toBeTruthy();
    expect(screen.getByText("it has no SKILL.md")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Take back letters" })).toBeNull();
  });

  it("offers approval only once a skill is open, with its instructions and files", async () => {
    await open();
    await screen.findByRole("button", { name: "Read letters" }, slow);
    expect(screen.queryByRole("button", { name: "Approve letters" })).toBeNull();
    await press("Read letters");
    expect(screen.getByLabelText("Instructions of letters").textContent).toBe("Steps of letters");
    await press("notes.md");
    expect((await screen.findByLabelText("notes.md of letters", undefined, slow)).textContent).toBe("text of notes.md");
    await press("Approve letters");
    await waitFor(() => expect(sent).toEqual([{ method: "PUT", path: "/v1/skills/letters/approval", body: { digest: "digest-letters" } }]), slow);
  });

  it("takes an approval back and shows why the server refused", async () => {
    refuse = "only the owner may do this";
    await open();
    await press("Take back dates");
    expect(await screen.findByText(/only the owner may do this/, undefined, slow)).toBeTruthy();
    expect(sent).toEqual([{ method: "DELETE", path: "/v1/skills/dates/approval" }]);
  });

  it("marks characters that cannot be seen", async () => {
    view.skills = [{ ...skill("letters", "new"), instructions: "a\u202eb" }];
    await open();
    await press("Read letters");
    expect(screen.getByTitle("A character you cannot see")).toBeTruthy();
  });

  it("asks for a key before approving when this browser sends none", async () => {
    setApiKey("");
    await open();
    await press("Read letters");
    expect((screen.getByRole("button", { name: "Approve letters" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByLabelText("API key")).toBeTruthy();
  });
});

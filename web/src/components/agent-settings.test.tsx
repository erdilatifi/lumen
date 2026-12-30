import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AgentFolder } from "./agent-folder";
import { AgentSwitch } from "./agent-switch";

let enabled: boolean;
let folder: string | null;
let sent: string[];

const respond = (path: string, init?: RequestInit) => {
  const method = init?.method ?? "GET";
  if (method !== "GET") sent.push(`${method} ${path} ${init?.body ?? ""}`.trim());
  if (path === "/v1/agent/settings") {
    if (method === "PUT") enabled = JSON.parse(String(init!.body)).enabled;
    return Response.json({ enabled });
  }
  if (method === "PUT") folder = JSON.parse(String(init!.body)).path;
  if (method === "DELETE") folder = null;
  return Response.json({ path: folder });
};

const show = (node: ReactNode) =>
  render(<QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>{node}</QueryClientProvider>);

describe("agent task settings", () => {
  beforeEach(() => {
    vi.stubGlobal("ResizeObserver", class { observe() {} unobserve() {} disconnect() {} });
    vi.stubGlobal("fetch", vi.fn(async (url: string, init?: RequestInit) => respond(String(url).replace(/^https?:\/\/[^/]+/, ""), init)));
    enabled = false;
    folder = null;
    sent = [];
  });
  afterEach(cleanup);

  it("switches agent tasks on", async () => {
    show(<AgentSwitch />);
    const toggle = screen.getByRole("switch");
    await waitFor(() => expect(toggle).toBeEnabled());
    expect(toggle.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(toggle);
    await waitFor(() => expect(toggle.getAttribute("aria-checked")).toBe("true"));
    expect(sent).toEqual(['PUT /v1/agent/settings {"enabled":true}']);
  });

  it("sets and removes the folder of a project", async () => {
    enabled = true;
    show(<AgentFolder project="p" />);
    fireEvent.change(await screen.findByLabelText("Folder path"), { target: { value: " /home/me/notes " } });
    fireEvent.click(screen.getByRole("button", { name: "Use this folder" }));
    fireEvent.click(await screen.findByRole("button", { name: "Remove" }));
    await screen.findByText("No folder. Tasks in this project cannot read or write files.");
    expect(sent).toEqual(['PUT /v1/projects/p/folder {"path":"/home/me/notes"}', "DELETE /v1/projects/p/folder"]);
  });

  it("shows no folder setting while agent tasks are switched off", async () => {
    show(<AgentFolder project="p" />);
    await waitFor(() => expect(fetch).toHaveBeenCalled());
    await new Promise((done) => setTimeout(done, 20));
    expect(screen.queryByLabelText("Folder path")).toBeNull();
  });
});

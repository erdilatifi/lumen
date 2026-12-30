import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { BackupCard } from "./backup-card";

vi.mock("@tanstack/react-router", () => ({ Link: ({ to, hash, children }: { to: string; hash?: string; children: string }) => <a href={hash ? `${to}#${hash}` : to}>{children}</a> }));

const daily = "/saved/lumen-2026-12-23";

function server(failed: string | null = null) {
  const sent: { path: string; method: string; body: string | null }[] = [];
  let pending = failed !== null;
  const fetch = vi.fn(async (path: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
    if (method !== "GET") sent.push({ path, method, body: (init?.body as string) ?? null });
    if (path === "/v1/backup/export") return new Response(JSON.stringify({ path: "/out/lumen-export" }));
    if (path === "/v1/backup/restore") {
      pending = method === "POST";
      return new Response(null, { status: 204 });
    }
    return new Response(JSON.stringify({ daily_folder: null, saved: [daily], restore_pending: pending, restore_error: pending ? failed : null, previous: [] }));
  });
  vi.stubGlobal("fetch", fetch);
  return sent;
}

function show() {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <BackupCard />
    </QueryClientProvider>,
  );
}

describe("BackupCard", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("says keys are not in the backup and exports into the chosen folder", async () => {
    const sent = server();
    show();
    expect(await screen.findByText(/Keys are not in the backup/, {}, { timeout: 8000 })).toBeDefined();
    fireEvent.change(screen.getByLabelText("Folder to export into"), { target: { value: " /out " } });
    fireEvent.click(screen.getByRole("button", { name: "Export everything" }));
    expect(await screen.findByText("Saved to /out/lumen-export", {}, { timeout: 8000 })).toBeDefined();
    expect(sent).toEqual([{ path: "/v1/backup/export", method: "POST", body: JSON.stringify({ folder: "/out" }) }]);
  });

  it("restores only after a confirmation and can cancel before the restart", async () => {
    const sent = server();
    show();
    fireEvent.click(await screen.findByRole("button", { name: daily }, { timeout: 8000 }));
    fireEvent.click(screen.getByRole("button", { name: "Restore" }));
    expect(sent).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Replace my data" }));
    expect(await screen.findByText(/Quit Lumen and start it again/, {}, { timeout: 8000 })).toBeDefined();
    expect(sent[0]).toEqual({ path: "/v1/backup/restore", method: "POST", body: JSON.stringify({ folder: daily }) });
    fireEvent.click(screen.getByRole("button", { name: "Cancel restore" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Restore" })).toBeDefined(), { timeout: 8000 });
    expect(sent[1]?.method).toBe("DELETE");
  });

  it("says why the last restore failed until it is cancelled", async () => {
    server("another program has the data open");
    show();
    expect(await screen.findByText(/did not work.*another program has the data open/, {}, { timeout: 8000 })).toBeDefined();
    fireEvent.click(screen.getByRole("button", { name: "Cancel restore" }));
    await waitFor(() => expect(screen.queryByText(/did not work/)).toBeNull(), { timeout: 8000 });
  });
});

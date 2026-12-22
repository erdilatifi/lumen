import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ShareItem } from "@/api/types";
import { ShareCard } from "./share-card";

const sharePreview = vi.hoisted(() => vi.fn());
vi.mock("@/api/backend-context", () => ({ backend: () => ({ sharePreview }) }));

const item: ShareItem = {
  claim_id: "0123456789",
  claim: "[EMAIL] wrote to Dana Reyes.",
  evidence: ["[EMAIL] wrote to Dana Reyes in May."],
  label: "supported",
  model: "lexical",
  reliability: "high",
  redactor: "rules-2",
  found: { email: 2 },
  possible_names: ["Dana Reyes"],
  redact: [],
  content_hash: "old",
  state: "not_shared",
  waiting_for: 0,
  blocked: null,
};

function show(shown: ShareItem, onConsent = vi.fn(() => Promise.resolve()), busy = false) {
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ShareCard item={shown} agreed busy={busy} onConsent={onConsent} onWithdraw={() => {}} />
    </QueryClientProvider>,
  );
  return onConsent;
}

describe("ShareCard", () => {
  afterEach(() => {
    cleanup();
    sharePreview.mockReset();
  });

  it("names the redactor and warns that rules alone may miss names", () => {
    show(item);
    expect(screen.getByText("redactor rules-2")).toBeInTheDocument();
    expect(screen.getByText(/Names of people may be missed/)).toBeInTheDocument();
  });

  it("gives no such warning when a name model took part or nothing can be shared", () => {
    show({ ...item, redactor: "rules-2+tagger@01234567" });
    expect(screen.getByText("redactor rules-2+tagger@01234567")).toBeInTheDocument();
    expect(screen.queryByText(/may be missed/)).toBeNull();
    cleanup();
    show({ ...item, blocked: "it has no trusted label" });
    expect(screen.queryByText(/may be missed/)).toBeNull();
  });

  it("asks for a new preview with the same terms when consent is refused", async () => {
    sharePreview.mockResolvedValue({ ...item, redact: ["Dana Reyes"], content_hash: "new", redactor: "rules-3" });
    const consent = show({ ...item, redact: ["Dana Reyes"] }, vi.fn(() => Promise.reject(new Error("409"))));
    fireEvent.click(screen.getByRole("button", { name: "Share this claim" }));
    expect(consent).toHaveBeenCalledWith("old", ["Dana Reyes"]);
    await waitFor(() => expect(screen.getByText("redactor rules-3")).toBeInTheDocument());
    expect(sharePreview).toHaveBeenCalledWith("0123456789", { redact: ["Dana Reyes"] });
    fireEvent.click(screen.getByRole("button", { name: "Share this claim" }));
    expect(consent).toHaveBeenLastCalledWith("new", ["Dana Reyes"]);
  });

  it("keeps the terms fixed while a consent or a preview is under way", async () => {
    const names = ["Redact all", "Dana Reyes", "Stop redacting May", "Share this claim", "Withdraw consent"];
    const shown: ShareItem = { ...item, redact: ["May"], state: "stale" };
    const controls = () => names.map((name) => screen.getByRole("button", { name }));
    show(shown, undefined, true);
    for (const control of controls()) expect(control).toBeDisabled();
    cleanup();
    sharePreview.mockReturnValue(new Promise(() => {}));
    show(shown);
    for (const control of controls()) expect(control).toBeEnabled();
    fireEvent.click(screen.getByRole("button", { name: "Dana Reyes" }));
    await waitFor(() => {
      for (const control of controls()) expect(control).toBeDisabled();
    });
  });
});

import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError, LiveBackend } from "@/api/backend";
import { ErrorNote } from "@/components/ui/misc";
import { plainError } from "@/text/errors";

const answered = (status: number, detail?: string, type?: string) => new ApiError(status, { status, detail, type, title: "Title" });

describe("errors in plain words", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  const failing = (reason: unknown) => {
    vi.stubGlobal("fetch", vi.fn(async () => Promise.reject(reason)));
    return new LiveBackend().collections().catch((error: unknown) => error);
  };

  it("says what to do when a request never reached Lumen", async () => {
    render(<ErrorNote error={await failing(new TypeError("Failed to fetch"))} />);
    expect(screen.getByRole("alert").textContent).toBe("Lumen is not answering. Check that it is still running, then try again.");
  });

  it("does not blame a silent server for a fault of the page", () => {
    expect(plainError(new TypeError("Cannot read properties of undefined"))).toBe("Something went wrong inside Lumen. Try again.");
  });

  it("leaves a request that was stopped as it is", async () => {
    const stopped = new DOMException("stopped", "AbortError");
    expect(await failing(stopped)).toBe(stopped);
  });

  it("does not take a server message about a failed page for a silent server", () => {
    expect(plainError(answered(502, "upstream: the page failed to fetch"))).toBe("The page failed to fetch");
  });

  it("uses the shared words for a known problem type", () => {
    expect(plainError(answered(503, "no model connected: add a provider API key", "/problems/no-model-connected"))).toContain("No AI model is set up yet");
  });

  it("says what kind of thing was not found", () => {
    expect([plainError(answered(404, "not found: project 'x'")), plainError(answered(404, "not found: claim '7' of trace 't'"))]).toEqual(["This project was not found.", "This claim was not found."]);
  });

  it("keeps a sentence from the server and drops its internal label", () => {
    expect([
      plainError(answered(403, "forbidden: this file is read-only")),
      plainError(answered(403, "llm policy: a judge may not take a tool turn")),
      plainError(answered(404, "not found: organising is switched off")),
    ]).toEqual(["This file is read-only", "A judge may not take a tool turn", "Organising is switched off"]);
  });

  it("answers by status when the server gives no sentence", () => {
    expect([401, 403, 404, 413, 429, 500].map((status) => plainError(answered(status)))).toEqual([
      "Lumen did not accept the key for this. Enter the key again.",
      "This is not allowed.",
      "This was not found.",
      "This is too large for Lumen to take in.",
      "Too many requests at once. Wait a moment, then try again.",
      "Something went wrong inside Lumen. Try again.",
    ]);
    expect(plainError(answered(502, "upstream: HTTP 503"))).toBe("An outside service did not answer properly. Try again later.");
  });

  it("leaves a message of the app as it is", () => {
    expect(plainError(new Error("Replay mode is read-only."))).toBe("Replay mode is read-only.");
  });
});

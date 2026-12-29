import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createClient } from "@/api/client";
import type { ActionView, QuestionView } from "@/api/types";
import { ActionsList } from "./actions-list";

const question = (more: Partial<QuestionView> = {}): QuestionView => ({
  content: { kind: "text", text: "pay" },
  before: "old",
  after: "pay\u202Eexe",
  reason: "not_allowed_yet",
  answers: ["no", "once"],
  expired: false,
  ...more,
});
const action = (more: Partial<ActionView> = {}): ActionView => ({
  id: "a1",
  task_id: "t",
  tool: "write_project_file",
  target: "project file note.txt",
  class: "undoable",
  state: "waiting",
  note: "",
  asked_by: "owner",
  created_at: Date.now(),
  decided_by: null,
  ended_at: null,
  can_undo: false,
  question: question(),
  ...more,
});

let listed: ActionView[] = [];
let sent: [string, unknown][] = [];

const json = (body: unknown) => new Response(JSON.stringify(body));
async function answer(url: string, init?: RequestInit) {
  if (url === "/v1/actions") return json(listed);
  const body = JSON.parse(String(init?.body));
  sent.push([url, body]);
  if (url.endsWith("/answer")) return new Response(null, { status: 204 });
  const text = (text: string) => ({ kind: "text", text });
  return json(body.seen ? { outcome: "ended", action: listed[0] } : { outcome: "changed_since", state: "h1", now: text("mine"), saved: text("old") });
}

const show = () =>
  render(
    <QueryClientProvider client={createClient()}>
      <ActionsList />
    </QueryClientProvider>,
  );

describe("Actions", () => {
  beforeEach(() => {
    sent = [];
    listed = [action()];
    localStorage.setItem("lumen.apiKey", "lmn_saved");
    vi.stubGlobal("fetch", vi.fn(answer));
  });
  afterEach(() => {
    cleanup();
    localStorage.clear();
    vi.unstubAllGlobals();
  });

  it("shows where, who asked and the exact content, naming hidden characters", async () => {
    show();
    expect(await screen.findByText("project file note.txt")).toBeTruthy();
    expect(screen.getByText(/asked by owner/)).toBeTruthy();
    expect(screen.getByLabelText("Now").textContent).toBe("old");
    expect(screen.getByLabelText("After").textContent).toBe("payU+202Eexe");
    fireEvent.click(screen.getByRole("button", { name: "Yes, once" }));
    await waitFor(() => expect(sent).toEqual([["/v1/actions/a1/answer", { answer: "once" }]]));
  });

  it("takes only a no from a browser without a key until one is entered", async () => {
    localStorage.clear();
    show();
    expect(await screen.findByText("lumen key create <name>")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Yes, once" })).toHaveProperty("disabled", true);
    expect(screen.getByRole("button", { name: "No" })).toHaveProperty("disabled", false);
    fireEvent.change(screen.getByLabelText("API key"), { target: { value: "lmn_typed" } });
    fireEvent.click(screen.getByRole("button", { name: "Use key" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Yes, once" })).toHaveProperty("disabled", false));
    expect(screen.queryByLabelText("API key")).toBeNull();
    expect(localStorage.getItem("lumen.apiKey")).toBe("lmn_typed");
  });

  it("takes only a no for an expired question", async () => {
    listed = [action({ question: question({ expired: true }) })];
    show();
    expect((await screen.findByRole<HTMLButtonElement>("button", { name: "Yes, once" })).disabled).toBe(true);
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "No" }).disabled).toBe(false);
  });

  it("asks again before an undo replaces a file that changed", async () => {
    listed = [action({ state: "done", question: null, can_undo: true })];
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Undo" }));
    expect((await screen.findByLabelText("There now")).textContent).toBe("mine");
    fireEvent.click(screen.getByRole("button", { name: "Undo anyway" }));
    await waitFor(() => expect(sent.at(-1)).toEqual(["/v1/actions/a1/undo", { seen: "h1" }]));
  });

  it("says content is not text and shows its size and digest", async () => {
    listed = [action({ question: question({ content: { kind: "bytes", size: 2, sha256: "ab12" }, before: null, after: null }) })];
    show();
    expect((await screen.findByLabelText("Exact content")).textContent).toBe("Not text: 2 bytes, SHA-256 ab12");
  });

  it("says once that the line endings differ", async () => {
    listed = [action({ question: question({ before: "a\r\nb\r\n", after: "a\nb\n" }) })];
    show();
    expect(await screen.findByText("Line endings differ. Now: Windows (CRLF). After: Unix (LF).")).toBeTruthy();
    expect(screen.getByLabelText("Now").textContent).not.toContain("U+000D");
  });

  it("names hidden characters in the note", async () => {
    listed = [action({ note: "read a\u202Eb", question: null })];
    show();
    expect(await screen.findByText("U+202E")).toBeTruthy();
  });
});

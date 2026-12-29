import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import { createElement, type ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";
import { isPicture, placeFor, problemsWith, reading, unread, useAttachments } from "./use-attachments";

describe("files added to a chat", () => {
  const linked = (id: string, access: "read" | "write") => ({ collection: { id }, display_name: id, access }) as never;

  it("go only where the project may write", () => {
    expect(placeFor([linked("r", "read"), linked("w", "write"), linked("x", "write")], "x")).toMatchObject({ display_name: "x" });
    expect(placeFor([linked("r", "read"), linked("w", "write")], "r")).toMatchObject({ display_name: "w" });
    expect(placeFor([linked("r", "read")], "r")).toBeUndefined();
  });

  it("count as read once the server says so", () => {
    expect(reading([{ status: "succeeded" }, { status: "running" }])).toBe(true);
    expect(unread([{ status: "succeeded" }, { status: "queued" }])).toBe(false);
    expect(unread([{ status: "succeeded" }, { status: "failed" }])).toBe(true);
  });

  it("are followed by their own jobs, not by the list of the newest ones", async () => {
    const answers: [RegExp, unknown][] = [
      [/projects\/.*\/collections$/, { collections: [linked("w", "write")], hidden: 0 }],
      [/jobs\/mine$/, { id: "mine", status: "failed" }],
    ];
    const asked: string[] = [];
    vi.stubGlobal("fetch", vi.fn(async (url: string) => {
      asked.push(url);
      return Response.json(answers.find(([path]) => path.test(url))?.[1] ?? { id: "mine" });
    }));
    const wrapper = ({ children }: { children: ReactNode }) => createElement(QueryClientProvider, { client: new QueryClient() }, children);
    const { result } = renderHook(() => useAttachments("p", undefined), { wrapper });
    act(() => result.current.add([Object.assign(new File(["a"], "a.md"), { text: async () => "a" })]));
    await waitFor(() => expect(asked.some((url) => /jobs\/mine$/.test(url)), asked.join()).toBe(true));
    await waitFor(() => expect(result.current).toMatchObject({ waiting: false, failed: true }));
    vi.unstubAllGlobals();
  });

  it("are refused with a reason", () => {
    expect(isPicture({ name: "A.PNG" })).toBe(true);
    expect(isPicture({ name: "notes.md", type: "text/markdown" })).toBe(false);
    expect(problemsWith({ pictures: 1, unsupported: 0, tooLarge: 0 })).toEqual(["Pictures cannot be added yet."]);
  });
});

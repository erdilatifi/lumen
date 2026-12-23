import { MutationObserver, QueryObserver, onlineManager } from "@tanstack/react-query";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createClient } from "@/api/client";

afterEach(() => onlineManager.setOnline(true));

describe("Requests to the local server while the computer is offline", () => {
  it("still reads", async () => {
    onlineManager.setOnline(false);
    const read = vi.fn(async () => "ready");
    const query = new QueryObserver(createClient(), { queryKey: ["local"], queryFn: read });
    const stop = query.subscribe(() => {});
    await vi.waitFor(() => expect(query.getCurrentResult().data).toBe("ready"));
    expect(read).toHaveBeenCalledTimes(1);
    stop();
  });

  it("still writes", async () => {
    onlineManager.setOnline(false);
    const write = vi.fn(async (name: string) => name);
    const mutation = new MutationObserver(createClient(), { mutationFn: write });
    void mutation.mutate("notes");
    await vi.waitFor(() => expect(mutation.getCurrentResult().data).toBe("notes"));
    expect(write).toHaveBeenCalledTimes(1);
  });
});

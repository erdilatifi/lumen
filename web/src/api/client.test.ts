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

describe("Requests to a server on another machine", () => {
  it("repeats a failed read when the network returns", async () => {
    const client = createClient();
    client.mount();
    const read = vi.fn(async () => "ready");
    read.mockRejectedValueOnce(new Error("unreachable"));
    const query = new QueryObserver(client, { queryKey: ["remote"], queryFn: read, retry: false });
    const stop = query.subscribe(() => {});
    onlineManager.setOnline(false);
    await vi.waitFor(() => expect(query.getCurrentResult().isError).toBe(true));
    onlineManager.setOnline(true);
    await vi.waitFor(() => expect(query.getCurrentResult().data).toBe("ready"));
    expect(read).toHaveBeenCalledTimes(2);
    stop();
    client.unmount();
  });
});

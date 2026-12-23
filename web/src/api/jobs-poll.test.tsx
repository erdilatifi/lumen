import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useJobs } from "@/api/queries";
import type { Job } from "@/api/types";

const jobs = vi.fn<() => Promise<Job[]>>();

vi.mock("@/api/backend-context", () => ({ backend: () => ({ jobs }) }));

const askedWithin = async (status: Job["status"], ms: number) => {
  jobs.mockResolvedValue([{ id: "j1", status } as Job]);
  const client = new QueryClient();
  renderHook(() => useJobs(true), {
    wrapper: ({ children }: { children: ReactNode }) => <QueryClientProvider client={client}>{children}</QueryClientProvider>,
  });
  await act(() => vi.advanceTimersByTimeAsync(0));
  jobs.mockClear();
  await act(() => vi.advanceTimersByTimeAsync(ms));
  return jobs.mock.calls.length;
};

describe("Job polling", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    jobs.mockReset();
  });

  it("follows work in progress every second", async () => {
    expect(await askedWithin("running", 3000)).toBe(3);
    cleanup();
    expect(await askedWithin("queued", 3000)).toBe(3);
  });

  it("looks only now and then while nothing runs", async () => {
    expect(await askedWithin("succeeded", 9000)).toBe(0);
    expect(jobs).not.toHaveBeenCalled();
    await act(() => vi.advanceTimersByTimeAsync(1000));
    expect(jobs).toHaveBeenCalledTimes(1);
  });
});

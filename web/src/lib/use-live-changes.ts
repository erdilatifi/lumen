import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { backend } from "@/api/backend-context";
import { keys } from "@/api/queries";
import type { AppEvent } from "@/api/types";

const FIRST_WAIT_MS = 1_000;
const LONGEST_WAIT_MS = 30_000;

const pause = (ms: number, signal: AbortSignal) =>
  new Promise<void>((resolve) => {
    const timer = setTimeout(resolve, ms);
    signal.addEventListener("abort", () => (clearTimeout(timer), resolve()), { once: true });
  });

export function refresh(client: QueryClient, event: AppEvent) {
  const stale = (queryKey: readonly unknown[]) => void client.invalidateQueries({ queryKey });
  if (event.type === "resync" || event.type === "job") stale(keys.jobs);
  if (event.type === "resync") stale(["lineage"]);
  if (event.type === "answer") stale(keys.lineage(event.answer_id));
  if (event.type === "resync" || event.type === "answer") stale(keys.answerChanges);
}

async function follow(client: QueryClient, signal: AbortSignal) {
  let wait = FIRST_WAIT_MS;
  while (!signal.aborted) {
    try {
      for await (const event of backend().events(signal)) {
        wait = FIRST_WAIT_MS;
        refresh(client, event);
      }
    } catch {
      wait = Math.min(wait * 2, LONGEST_WAIT_MS);
    }
    await pause(wait, signal);
  }
}

export function useLiveChanges() {
  const client = useQueryClient();
  useEffect(() => {
    if (backend().mode !== "live") return;
    const controller = new AbortController();
    void follow(client, controller.signal);
    return () => controller.abort();
  }, [client]);
}

import { hashKey, useQueryClient, type QueryClient, type QueryKey } from "@tanstack/react-query";
import { useEffect } from "react";
import { backend } from "@/api/backend-context";
import { keys } from "@/api/queries";
import type { AppEvent } from "@/api/types";

const COLLECT_MS = 250;
const FIRST_WAIT_MS = 1_000;
const LONGEST_WAIT_MS = 30_000;

const pause = (ms: number, signal: AbortSignal) =>
  new Promise<void>((resolve) => {
    const timer = setTimeout(resolve, ms);
    signal.addEventListener("abort", () => (clearTimeout(timer), resolve()), { once: true });
  });

const outdated = (event: AppEvent): QueryKey[] => {
  if (event.type === "job") return [keys.jobs];
  if (event.type === "answer") return [keys.lineage(event.answer_id), keys.answerChanges];
  return [keys.jobs, ["lineage"], keys.answerChanges];
};

function collector(client: QueryClient, signal: AbortSignal) {
  const waiting = new Map<string, QueryKey>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const readAgain = () => {
    timer = undefined;
    waiting.forEach((queryKey) => void client.invalidateQueries({ queryKey }));
    waiting.clear();
  };
  signal.addEventListener("abort", () => clearTimeout(timer), { once: true });
  return (event: AppEvent) => {
    outdated(event).forEach((key) => waiting.set(hashKey(key), key));
    timer ??= setTimeout(readAgain, COLLECT_MS);
  };
}

async function follow(client: QueryClient, signal: AbortSignal) {
  const collect = collector(client, signal);
  let wait = FIRST_WAIT_MS;
  while (!signal.aborted) {
    try {
      for await (const event of backend().events(signal)) {
        wait = FIRST_WAIT_MS;
        collect(event);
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
    let controller: AbortController | undefined;
    const followWhileVisible = () => {
      controller?.abort();
      if (document.hidden) return;
      controller = new AbortController();
      void follow(client, controller.signal);
    };
    followWhileVisible();
    document.addEventListener("visibilitychange", followWhileVisible);
    return () => {
      document.removeEventListener("visibilitychange", followWhileVisible);
      controller?.abort();
    };
  }, [client]);
}

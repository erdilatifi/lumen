import type { SourceSignalKind } from "@/api/backend";
import { backend } from "@/api/backend-context";

export function sendSignal(state: { done?: { trace_id: string } | null }, kind: SourceSignalKind, tag: string) {
  if (!state.done || backend().mode !== "live") return;
  backend()
    .signal(state.done.trace_id, kind, tag)
    .catch(() => undefined);
}

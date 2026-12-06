import type { EventOf, QueryEvent } from "@/api/types";

export type AnswerStatus = NonNullable<EventOf<"done">["status"]>;

export const PROVISIONAL_PREFIX = "Unverified draft: unsupported sentences are not removed.";
export const DEFAULT_ABSTAIN = "No answer: the evidence was too weak.";

export type FinalAnswer =
  | { ok: true; status: Exclude<AnswerStatus, "failed">; text: string }
  | { ok: false; reason: "failed" | "incomplete"; message: string };

export function statusOf(done: EventOf<"done">): AnswerStatus {
  return done.status ?? (done.abstained ? "abstained" : "provisional");
}

export function settle(done: EventOf<"done">, abstainMessage: string | null): FinalAnswer {
  const status = statusOf(done);
  switch (status) {
    case "failed":
      return { ok: false, reason: "failed", message: `generation failed: ${done.error ?? "unknown error"}` };
    case "abstained":
      return { ok: true, status, text: abstainMessage ?? DEFAULT_ABSTAIN };
    case "verified":
      return { ok: true, status, text: done.verified_answer ?? "" };
    case "provisional":
      return { ok: true, status, text: done.verified_answer ?? done.answer };
  }
}

export function finalAnswer(events: QueryEvent[]): FinalAnswer {
  let abstainMessage: string | null = null;
  for (const event of events) {
    if (event.type === "error") return { ok: false, reason: "failed", message: `generation failed: ${event.message}` };
    if (event.type === "abstain") abstainMessage = event.message;
    if (event.type === "done") return settle(event, abstainMessage);
  }
  return { ok: false, reason: "incomplete", message: "the answer stream ended before it finished" };
}

export function display(answer: FinalAnswer): string {
  if (!answer.ok) return answer.message;
  return answer.status === "provisional" ? `${PROVISIONAL_PREFIX}\n\n${answer.text}` : answer.text;
}

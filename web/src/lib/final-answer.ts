import type { EventOf, QueryEvent } from "@/api/types";
import { FINAL_ANSWER_WORDS } from "@/text/final-answer";

type AnswerStatus = NonNullable<EventOf<"done">["status"]>;

export const PROVISIONAL_PREFIX = FINAL_ANSWER_WORDS.unverifiedDraftUnsupportedSentences;
export const DEFAULT_ABSTAIN = FINAL_ANSWER_WORDS.noAnswerTheEvidence;

export type FinalAnswer =
  | { ok: true; status: Exclude<AnswerStatus, "failed">; text: string }
  | { ok: false; reason: "failed" | "incomplete"; message: string };

function statusOf(done: EventOf<"done">): AnswerStatus {
  return done.status ?? (done.abstained ? "abstained" : "provisional");
}

export function settle(done: EventOf<"done">, abstainMessage: string | null): FinalAnswer {
  const status = statusOf(done);
  switch (status) {
    case "failed":
      return { ok: false, reason: "failed", message: FINAL_ANSWER_WORDS.generationFailed(done.error ?? "unknown error") };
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
    if (event.type === "error") return { ok: false, reason: "failed", message: FINAL_ANSWER_WORDS.generationFailed(event.message) };
    if (event.type === "abstain") abstainMessage = event.message;
    if (event.type === "done") return settle(event, abstainMessage);
  }
  return { ok: false, reason: "incomplete", message: FINAL_ANSWER_WORDS.theAnswerStreamEnded };
}

export function display(answer: FinalAnswer): string {
  if (!answer.ok) return answer.message;
  return answer.status === "provisional" ? `${PROVISIONAL_PREFIX}\n\n${answer.text}` : answer.text;
}

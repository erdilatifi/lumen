import type { AskState } from "./use-ask";
import { formatMs, formatScore } from "./utils";
import { PIPELINE_WORDS } from "@/text/pipeline";

export type Phase = "idle" | "search" | "generate" | "verify" | "answered" | "abstained" | "interrupted";

type StageState = "pending" | "active" | "done" | "skipped";

export interface Stage {
  key: "retrieve" | "pack" | "generate" | "verify" | "decide";
  label: string;
  state: StageState;
  detail: string;
}

export const PHASE_LABEL: Record<Phase, string> = {
  idle: "idle",
  search: "searching the index",
  generate: "generating from evidence",
  verify: "checking each sentence",
  answered: "answered",
  abstained: "abstained",
  interrupted: "interrupted",
};

export const PLAIN_PHASE_LABEL: Record<Phase, string> = {
  idle: "ready",
  search: "searching your documents",
  generate: "writing the answer",
  verify: "checking each sentence",
  answered: "answered",
  abstained: "not answered",
  interrupted: "interrupted",
};

export function phaseOf(state: AskState): Phase {
  if (state.status === "retrieving") return "search";
  if (state.abstain) return "abstained";
  if (state.status === "incomplete" || state.status === "error") return "interrupted";
  if (state.status === "done") return "answered";
  if (state.status === "streaming") return Object.keys(state.claims).length ? "verify" : "generate";
  return "idle";
}

export function stagesOf(state: AskState): Stage[] {
  const phase = phaseOf(state);
  const { retrieval, done, abstain } = state;
  const claims = Object.values(state.claims);
  const supported = claims.filter((c) => c.verdict === "supported").length;
  const settled = phase === "answered" || phase === "abstained";
  const after = (active: Phase, reached: boolean, ran: boolean): StageState =>
    phase === active ? "active" : reached ? (ran ? "done" : "skipped") : "pending";
  return [
    {
      key: "retrieve",
      label: PIPELINE_WORDS.retrieve,
      state: phase === "search" ? "active" : retrieval ? "done" : "pending",
      detail: retrieval ? `${retrieval.hits.length} hits · ${formatMs(retrieval.timings.total_ms)}` : "dense + keyword, fused",
    },
    {
      key: "pack",
      label: PIPELINE_WORDS.pack,
      state: retrieval ? "done" : "pending",
      detail: retrieval ? PIPELINE_WORDS.passagesInBudget(retrieval.sources.length) : PIPELINE_WORDS.fitTheTokenBudget,
    },
    {
      key: "generate",
      label: PIPELINE_WORDS.generate,
      state: after("generate", phase === "verify" || settled, state.answer.length > 0),
      detail: done && state.answer ? PIPELINE_WORDS.firstToken(formatMs(done.timings.first_token_ms)) : phase === "generate" ? "streaming" : PIPELINE_WORDS.answerFromThePassages,
    },
    {
      key: "verify",
      label: PIPELINE_WORDS.verify,
      state: after("verify", settled, claims.length > 0),
      detail: claims.length ? `${supported} of ${claims.length} supported` : PIPELINE_WORDS.eachSentenceAgainstIts,
    },
    {
      key: "decide",
      label: PIPELINE_WORDS.decide,
      state: settled ? "done" : "pending",
      detail: abstain
        ? `abstained · ${abstain.reason.replace(/_/g, " ")}`
        : done
          ? `answered · confidence ${formatScore(done.confidence, 2)}`
          : "answer or abstain",
    },
  ];
}

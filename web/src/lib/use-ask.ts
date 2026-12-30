import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useRef, useState } from "react";
import { ApiError, type AskRequest } from "@/api/backend";
import { backend } from "@/api/backend-context";
import type { CheckedClaim, EventOf, QueryEvent } from "@/api/types";
import { type FinalAnswer, settle } from "./final-answer";

export interface AskState {
  status: "idle" | "retrieving" | "streaming" | "done" | "incomplete" | "error";
  query: string;
  retrieval: EventOf<"retrieval"> | null;
  answer: string;
  claims: Record<number, CheckedClaim>;
  citations: Record<number, string[]>;
  abstain: EventOf<"abstain"> | null;
  failedModel?: EventOf<"model_failed">;
  done: EventOf<"done"> | null;
  final: FinalAnswer | null;
  error: string | null;
  problem?: string;
  events: QueryEvent[];
}

const initial: AskState = {
  status: "idle",
  query: "",
  retrieval: null,
  answer: "",
  claims: {},
  citations: {},
  abstain: null,
  done: null,
  final: null,
  error: null,
  events: [],
};

export function reduce(state: AskState, event: QueryEvent): AskState {
  if (state.status === "error" || state.status === "done") return state;
  const events = [...state.events, event];
  switch (event.type) {
    case "started":
    case "context":
    case "memory":
    case "sections":
      return { ...state, events };
    case "retrieval":
      return { ...state, events, status: "streaming", retrieval: event };
    case "token":
      return { ...state, events, answer: state.answer + event.text };
    case "citation":
      return { ...state, events, citations: { ...state.citations, [event.sentence_index]: event.source_tags } };
    case "claim_check": {
      const { type, ...claim } = event;
      return { ...state, events, claims: { ...state.claims, [claim.sentence_index]: claim } };
    }
    case "model_failed":
      return { ...state, events, failedModel: event };
    case "abstain":
      return { ...state, events, abstain: event };
    case "done": {
      const final = settle(event, state.abstain?.message ?? null);
      const answer = event.answer || state.answer;
      if (!final.ok) return { ...state, events, status: "error", done: event, final, answer, error: final.message };
      return { ...state, events, status: "done", done: event, final, answer };
    }
    case "error":
      return { ...state, events, status: "error", error: event.message };
  }
}

export function finish(state: AskState): AskState {
  return state.status === "retrieving" || state.status === "streaming" ? { ...state, status: "incomplete" } : state;
}

export function useAsk() {
  const [state, setState] = useState<AskState>(initial);
  const abort = useRef<AbortController | null>(null);
  const client = useQueryClient();

  const ask = useCallback(
    async (req: AskRequest) => {
      abort.current?.abort();
      const controller = new AbortController();
      abort.current = controller;
      let current: AskState = { ...initial, status: "retrieving", query: req.query };
      setState(current);
      try {
        for await (const event of backend().ask(req, controller.signal)) {
          current = reduce(current, event);
          setState(current);
        }
        current = finish(current);
        setState(current);
        client.invalidateQueries({ queryKey: ["traces"] });
      } catch (e) {
        if (!controller.signal.aborted) setState({ ...current, status: "error", error: e instanceof Error ? e.message : String(e), problem: e instanceof ApiError ? e.problem.type : undefined });
      }
    },
    [client],
  );

  const stop = useCallback(() => abort.current?.abort(), []);
  const reset = useCallback(() => (abort.current?.abort(), setState(initial)), []);
  return { state, ask, stop, reset };
}

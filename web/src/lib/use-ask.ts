import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useRef, useState } from "react";
import type { AskRequest } from "@/api/backend";
import { backend } from "@/api/backend-context";
import type { ClaimCheck, EventOf, QueryEvent } from "@/api/types";

export interface AskState {
  status: "idle" | "retrieving" | "streaming" | "done" | "error";
  query: string;
  retrieval: EventOf<"retrieval"> | null;
  answer: string;
  claims: Record<number, ClaimCheck>;
  citations: Record<number, string[]>;
  abstain: EventOf<"abstain"> | null;
  done: EventOf<"done"> | null;
  error: string | null;
  events: QueryEvent[];
  stamps: number[];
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
  error: null,
  events: [],
  stamps: [],
};

export function reduce(state: AskState, event: QueryEvent): AskState {
  const events = [...state.events, event];
  switch (event.type) {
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
    case "abstain":
      return { ...state, events, abstain: event };
    case "done":
      return { ...state, events, status: "done", done: event, answer: event.answer || state.answer };
    case "error":
      return { ...state, events, status: "error", error: event.message };
  }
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
          current = { ...reduce(current, event), stamps: [...current.stamps, performance.now()] };
          setState(current);
        }
        if (current.status === "streaming") setState({ ...current, status: "done" });
        client.invalidateQueries({ queryKey: ["traces"] });
      } catch (e) {
        if (!controller.signal.aborted) setState({ ...current, status: "error", error: e instanceof Error ? e.message : String(e) });
      }
    },
    [client],
  );

  const stop = useCallback(() => abort.current?.abort(), []);
  const reset = useCallback(() => (abort.current?.abort(), setState(initial)), []);
  return { state, ask, stop, reset };
}

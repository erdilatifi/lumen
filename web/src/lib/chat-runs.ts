import type { QueryClient } from "@tanstack/react-query";
import { create } from "zustand";
import { ApiError } from "@/api/backend";
import { backend } from "@/api/backend-context";
import { announce } from "@/api/conversations";
import type { QueryEvent } from "@/api/types";
import type { ChatMessage, ChatPart } from "./chat";
import { settle } from "./final-answer";

export type AnswerMode = "auto" | "sources" | "chat";

export interface Ask {
  query: string;
  mode: AnswerMode;
  parentId: string | null;
  memory?: boolean;
  stored: number;
  again?: ChatMessage;
}

export interface Run {
  asked: Ask;
  question: ChatMessage;
  answer: ChatMessage;
  active: boolean;
  searched: boolean;
  settled: boolean;
}

interface Runs {
  runs: Record<string, Run>;
  put: (conversation: string, run: Run) => void;
}

export const useRuns = create<Runs>()((set) => ({
  runs: {},
  put: (conversation, run) => set((s) => ({ runs: { ...s.runs, [conversation]: run } })),
}));

const PROBLEMS: Record<string, string> = {
  "/problems/no-model-connected": "No AI model is set up yet. Start one on this computer, or set up an online AI service, then try again.",
};
export const LOST = "The connection to Lumen was lost before the answer was finished.";
const UNSENT = "answering";
const BROKEN = "Something went wrong while this answer was written.";

const KINDS = { checked: "checked", mixed: "model", model: "model", not_found: "not_found", incomplete: null } as const;

const text = (value: string): ChatPart[] => (value ? [{ type: "text", text: value }] : []);

export function begin(asked: Ask, now = Date.now()): Run {
  const base = { trace_ids: [], created_at: now };
  const question: ChatMessage = asked.again ?? {
    ...base,
    id: "asked",
    parent_id: asked.parentId,
    role: "user",
    status: "done",
    answer_kind: null,
    parts: text(asked.query),
  };
  return {
    asked,
    question,
    answer: { ...base, id: UNSENT, parent_id: question.id, role: "assistant", status: "streaming", answer_kind: null, parts: [] },
    active: true,
    searched: false,
    settled: false,
  };
}

export function follow(run: Run, event: QueryEvent): Run {
  const answered = (change: Partial<ChatMessage>, rest: Partial<Run> = {}): Run => {
    const used = run.answer.parts.filter((p) => p.type === "memory");
    return { ...run, ...rest, answer: { ...run.answer, ...change, ...(change.parts && { parts: [...change.parts, ...used] }) } };
  };
  switch (event.type) {
    case "started": {
      const question = { ...run.question, id: event.question_id ?? run.question.id };
      return { ...run, question, answer: { ...run.answer, id: event.message_id ?? run.answer.id, parent_id: question.id } };
    }
    case "retrieval":
      return { ...run, searched: true };
    case "memory":
      return { ...run, answer: { ...run.answer, parts: [...run.answer.parts, { type: "memory", facts: event.facts }] } };
    case "token":
      return answered({ parts: text((run.answer.parts.find((p) => p.type === "text")?.text ?? "") + event.text) });
    case "sections": {
      const parts: ChatPart[] = event.sections.map((s) => (event.basis === "checked" || !run.searched ? { type: "text", text: s.text } : { type: "section", ...s }));
      if (event.provenance) parts.push({ type: "provenance", provenance: event.provenance });
      if (event.unsearched?.length) parts.push({ type: "unsearched", collections: event.unsearched });
      return answered({ answer_kind: KINDS[event.basis], parts }, { settled: true });
    }
    case "done": {
      const trace_ids = [event.trace_id];
      if (event.status === "failed") return answered({ status: "failed", trace_ids, problem: run.answer.problem ?? BROKEN });
      if (!event.trace_id) return answered({ status: "done" });
      if (run.settled) return answered({ status: "done", trace_ids });
      const final = settle(event, null);
      const checked = final.ok && final.status === "verified";
      return answered({ status: "done", trace_ids, answer_kind: checked ? "checked" : "model", parts: text(final.ok ? final.text : event.answer) });
    }
    case "error":
      return answered({ status: "failed", problem: BROKEN });
    default:
      return run;
  }
}

export function leave(run: Run, change: Partial<ChatMessage>): Run {
  return { ...run, active: false, answer: run.answer.status === "streaming" ? { ...run.answer, ...change } : run.answer };
}

export function problemOf(error: unknown): string {
  if (!(error instanceof ApiError)) return LOST;
  return PROBLEMS[error.problem.type ?? ""] ?? error.message;
}

export function withRun(stored: ChatMessage[], run: Run | undefined): ChatMessage[] {
  if (!run) return stored;
  if (!run.active && run.answer.id === UNSENT && stored.length > run.asked.stored) return stored;
  const out = stored.some((m) => m.id === run.question.id) ? [...stored] : [...stored, run.question];
  const at = out.findIndex((m) => m.id === run.answer.id);
  if (at < 0) return [...out, run.answer];
  if (run.active || out[at]!.status === "streaming") out[at] = run.answer;
  return out;
}

const controllers = new Map<string, AbortController>();

export const stopRun = (conversation: string) => controllers.get(conversation)?.abort();

export async function startRun(client: QueryClient, conversation: string, asked: Ask): Promise<void> {
  if (useRuns.getState().runs[conversation]?.active) return;
  const controller = new AbortController();
  controllers.set(conversation, controller);
  const { put } = useRuns.getState();
  let run = begin(asked);
  const show = (next: Run) => {
    run = next;
    put(conversation, run);
  };
  show(run);
  try {
    const events: AsyncIterable<QueryEvent> = backend().ask(
      { collection: "", query: asked.query, conversation_id: conversation, mode: asked.mode, parent_id: asked.parentId, ...(asked.memory && { memory: true }) },
      controller.signal,
    );
    for await (const event of events) {
      if (controller.signal.aborted) break;
      show(follow(run, event));
      if (event.type === "started") announce(client, conversation);
    }
    show(leave(run, controller.signal.aborted ? { status: "stopped" } : { status: "failed", problem: LOST }));
  } catch (error) {
    show(leave(run, controller.signal.aborted ? { status: "stopped" } : { status: "failed", problem: problemOf(error) }));
  }
  controllers.delete(conversation);
  announce(client, conversation);
}

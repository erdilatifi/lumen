import type { AnswerLineage, LinkedPlace, SentenceLineage, SentenceState, StateReason } from "@/api/types";

export const STATE_LABEL: Record<SentenceState, string> = {
  live: "Still supported",
  dirty: "To be checked again",
  withdrawn: "No longer supported",
  unknown: "Supported when written",
};

const REASON: Record<StateReason, string> = {
  checked: "A new check did not find support in the text there now.",
  document_changed: "The document changed.",
  place_changed: "The cited passage changed.",
  place_vanished: "The cited passage is no longer in the document.",
  document_removed: "The document was removed.",
  document_not_valid: "The document is out of date.",
};

export const reasonText = (reason: StateReason | null | undefined) => (reason ? REASON[reason] : "");

export type Standing = ReadonlyMap<number, SentenceState>;

export const isShaken = (state: SentenceState | undefined): state is "dirty" | "withdrawn" => state === "dirty" || state === "withdrawn";

export const shaken = (lineage: AnswerLineage | undefined): SentenceLineage[] =>
  (lineage?.sentences ?? []).filter((s) => isShaken(s.state));

export const standingOf = (lineage: AnswerLineage | undefined): Standing =>
  new Map(lineage?.sentences.map((s) => [s.sentence_index, s.state]));

export const stateIn = (standing: Standing | undefined, sentence: number): SentenceState | undefined =>
  standing && (standing.get(sentence) ?? "unknown");

export const movedPlaces = (places: LinkedPlace[]) => places.filter((p) => p.text !== p.current?.text);

export function day(ms: number, now = new Date()) {
  const date = new Date(ms);
  const year = date.getFullYear() === now.getFullYear() ? undefined : "numeric";
  return date.toLocaleDateString(undefined, { day: "numeric", month: "long", year });
}

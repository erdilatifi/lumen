import type { AnswerLineage, LinkedPlace, SentenceLineage, SentenceState, StateReason } from "@/api/types";
import { STANDING_WORDS } from "@/text/standing";

export const STATE_LABEL: Record<SentenceState, string> = {
  live: STANDING_WORDS.stillSupported,
  dirty: STANDING_WORDS.toBeCheckedAgain,
  withdrawn: STANDING_WORDS.noLongerSupported,
  unknown: STANDING_WORDS.supportedWhenWritten,
};

const REASON: Record<StateReason, string> = {
  checked: "A new check did not find support in the text there now.",
  document_changed: STANDING_WORDS.theDocumentChanged,
  place_changed: STANDING_WORDS.theCitedPassageChanged,
  place_vanished: STANDING_WORDS.theCitedPassageIs,
  document_removed: STANDING_WORDS.theDocumentWasRemoved,
  document_not_valid: STANDING_WORDS.theDocumentIsOut,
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

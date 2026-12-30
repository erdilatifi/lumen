import type { ConversationMessage, FileDate, FileOrigin, FileStatement, Provenance } from "@/api/types";

export interface ChatPart {
  type: string;
  text?: string;
  label?: string;
  collections?: string[];
  provenance?: Provenance;
  facts?: string[];
}

export interface ChatMessage {
  id: string;
  parent_id: string | null;
  role: "user" | "assistant";
  status: "done" | "streaming" | "stopped" | "failed";
  answer_kind: "model" | "checked" | "not_found" | null;
  parts: ChatPart[];
  trace_ids: string[];
  created_at: number;
  imported?: boolean;
  problem?: string;
}

export interface Step {
  message: ChatMessage;
  versions: string[];
}

export interface Block {
  text: string;
  unchecked: boolean;
}

const MAX_TITLE = 60;
const ROOT = "";

export const versionKey = (message: Pick<ChatMessage, "parent_id">) => message.parent_id ?? ROOT;

export function fromStored(stored: ConversationMessage): ChatMessage {
  return {
    id: stored.id,
    parent_id: stored.parent_id ?? null,
    role: stored.role,
    status: stored.status,
    answer_kind: stored.answer_kind ?? null,
    parts: stored.parts as ChatPart[],
    trace_ids: stored.trace_ids,
    created_at: stored.created_at,
    imported: stored.imported,
  };
}

export function visiblePath(messages: ChatMessage[], chosen: Record<string, string> = {}): Step[] {
  const known = new Map(messages.map((m) => [m.id, m]));
  const children = new Map<string, ChatMessage[]>();
  for (const m of messages) {
    const key = m.parent_id && known.has(m.parent_id) ? m.parent_id : ROOT;
    children.set(key, [...(children.get(key) ?? []), m]);
  }
  const latest = new Set<string>();
  for (let m = messages.at(-1); m && !latest.has(m.id); m = m.parent_id ? known.get(m.parent_id) : undefined) latest.add(m.id);
  const path: Step[] = [];
  let key = ROOT;
  for (;;) {
    const options = children.get(key);
    if (!options) return path;
    const message = options.find((m) => m.id === chosen[key]) ?? options.find((m) => latest.has(m.id)) ?? options.at(-1)!;
    path.push({ message, versions: options.map((m) => m.id) });
    key = message.id;
  }
}

export function blocks(message: ChatMessage): Block[] {
  return message.parts
    .filter((p) => (p.type === "text" || p.type === "section") && !!p.text)
    .map((p) => ({ text: p.text!, unchecked: p.type === "section" && p.label === "unchecked" }));
}

export const questionText = (message: ChatMessage) =>
  blocks(message)
    .map((b) => b.text)
    .join("\n\n");

export function titleFrom(question: string): string {
  const line = question.trim().replace(/\s+/g, " ");
  const chars = Array.from(line);
  if (chars.length <= MAX_TITLE) return line;
  const cut = chars.slice(0, MAX_TITLE).join("");
  const space = cut.lastIndexOf(" ");
  return `${(space > MAX_TITLE / 2 ? cut.slice(0, space) : cut).trimEnd()}…`;
}

const SOURCE_TAGS = /[ \t]*\[S\d+\]/g;

export const withoutTags = (text: string) => text.replace(SOURCE_TAGS, "");

export const NOT_CHECKED = "From the AI model, not checked";
export const CHECKED = "Checked against your files when it was written";
export const NOT_FOUND = "Lumen found no answer to this in your files.";

export const isIncomplete = (message: ChatMessage) =>
  message.role === "assistant" && message.status === "done" && message.answer_kind === null && message.parts.some((p) => p.type === "unsearched");

export function unsearchedNote(message: ChatMessage): string | null {
  const names = message.parts.flatMap((p) => (p.type === "unsearched" ? (p.collections ?? []) : [])).join(", ");
  if (!names) return null;
  return isIncomplete(message)
    ? `Lumen found no answer, but it could not search ${names}. The answer may be there.`
    : `Lumen could not search ${names}. There may be more about this in there.`;
}

const dateWords = ({ kind, at }: FileDate) => `${kind} ${new Date(at).toISOString().slice(0, 10)}`;

export const originWords = ({ date, owner }: FileOrigin) =>
  [dateWords(date), owner === "mine" ? "from you" : owner === "others" ? "from others" : null].filter(Boolean).join(", ");

export const usedFacts = (message: ChatMessage) => message.parts.flatMap((p) => (p.type === "memory" ? (p.facts ?? []) : []));

export const provenance = (message: ChatMessage) => message.parts.find((p) => p.type === "provenance")?.provenance;

export function provenanceNotes(message: ChatMessage): string[] {
  const said = (s: FileStatement) => `- ${s.name} (${dateWords(s.date)}): "${s.text}"`;
  const { disagreements = [], only_from_others = [] } = provenance(message) ?? {};
  const notes = disagreements.map((d) => `Two files disagree.\n${said(d.first)}\n${said(d.second)}`);
  if (only_from_others.length) notes.push(`This rests only on files from others:\n${only_from_others.map((s) => `- ${s}`).join("\n")}`);
  return notes;
}

export function answerText(message: ChatMessage): string {
  if (message.answer_kind === "not_found") return NOT_FOUND;
  const written = isIncomplete(message) ? [] : blocks(message);
  return [...written.map((b) => (b.unchecked && message.answer_kind ? `${NOT_CHECKED}:\n${withoutTags(b.text)}` : withoutTags(b.text))), ...provenanceNotes(message), unsearchedNote(message)]
    .filter(Boolean)
    .join("\n\n");
}

export type Piece = { code: string; language: string } | { prose: string };

export function pieces(text: string): Piece[] {
  const out: Piece[] = [];
  const prose = (part: string) => part.trim() && out.push({ prose: part.replace(/^\n+|\n+$/g, "") });
  let cursor = 0;
  for (const m of text.matchAll(/^[ \t]*```([^\n`]*)\n([\s\S]*?)(?:^[ \t]*```[ \t]*$|$(?![\s\S]))/gm)) {
    prose(text.slice(cursor, m.index));
    out.push({ code: m[2]!.replace(/\n$/, ""), language: m[1]!.trim() });
    cursor = m.index + m[0].length;
  }
  prose(text.slice(cursor));
  return out;
}

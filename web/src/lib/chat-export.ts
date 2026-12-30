import type { FileOrigin, TraceRecord } from "@/api/types";
import { answerText, blocks, CHECKED, isIncomplete, NOT_CHECKED, NOT_FOUND, originWords, pieces, provenance, provenanceNotes, questionText, unsearchedNote, type ChatMessage } from "./chat";
import { CHAT_EXPORT_WORDS } from "@/text/chat-export";

const SHOWN = { model: NOT_CHECKED, checked: CHECKED, not_found: NOT_FOUND };

const UNREAD_SOURCES = CHAT_EXPORT_WORDS.theSourcesOfThis;

type Cited = Pick<TraceRecord, "hits" | "sources">;

export function sourceLines(trace: Cited | undefined, answer: string, origins: FileOrigin[] = []): string[] {
  const names = new Map((trace?.hits ?? []).map((h) => [h.chunk.document_id, h.document_uri]));
  return (trace?.sources ?? [])
    .filter((s) => answer.includes(`[${s.tag}]`))
    .map((s) => {
      const origin = origins.find((o) => o.document_id === s.document_id);
      return `- ${s.tag}: ${names.get(s.document_id) ?? s.document_id}${origin ? ` (${originWords(origin)})` : ""}`;
    });
}

const inert = (text: string) =>
  text
    .replace(/!\[/g, "!\\[")
    .replace(/\](?=[(:])/g, "]\\")
    .replace(/(\\*)<(?=[a-z/!?])/gi, (_, slashes: string) => `${slashes}${slashes.length % 2 ? "" : "\\"}<`);

function fenced(code: string, language: string): string {
  const longest = Math.max(2, ...Array.from(code.matchAll(/`+/g), (run) => run[0].length));
  const fence = "`".repeat(longest + 1);
  return `${fence}${language}\n${code}\n${fence}`;
}

const plain = (text: string) =>
  pieces(text)
    .map((p) => ("code" in p ? fenced(p.code, p.language) : inert(p.prose)))
    .join("\n\n");

const spoken = (name: string, text: string) => `**${name}:**${text.startsWith("```") ? "\n\n" : " "}${text}`;

export function toMarkdown(title: string, messages: ChatMessage[], traces: Record<string, Cited | undefined>): string {
  const out = [`# ${inert(title) || CHAT_EXPORT_WORDS.untitledChat}`];
  for (const m of messages) {
    if (m.role === "user") {
      out.push(`## ${new Date(m.created_at).toISOString().slice(0, 16).replace("T", " ")} UTC\n\n${spoken("You", plain(questionText(m)))}`);
      continue;
    }
    if (m.answer_kind === "not_found" || isIncomplete(m)) {
      out.push(spoken("Lumen", plain(answerText(m))));
      continue;
    }
    const parts = blocks(m);
    const mixed = parts.some((b) => !b.unchecked) && parts.some((b) => b.unchecked);
    const text = parts.map((b) => (mixed && b.unchecked ? `*${NOT_CHECKED}:*\n\n${plain(b.text)}` : plain(b.text))).join("\n\n");
    out.push(spoken("Lumen", text));
    if (m.status !== "done") out.push("*This answer was not finished and not checked.*");
    else if (m.answer_kind && !mixed) out.push(`*${SHOWN[m.answer_kind]}*`);
    out.push(...provenanceNotes(m).map(inert));
    const note = unsearchedNote(m);
    if (note) out.push(`*${inert(note)}*`);
    const sources = m.trace_ids.flatMap((id) => sourceLines(traces[id], text, provenance(m)?.origins));
    if (sources.length) out.push(`Sources:\n${sources.map(inert).join("\n")}`);
    if (m.trace_ids.some((id) => !traces[id]) && /\[S\d+\]/.test(text)) out.push(`*${UNREAD_SOURCES}*`);
  }
  return `${out.join("\n\n")}\n`;
}

export function fileName(title: string): string {
  const safe = title
    .replace(/[^\p{L}\p{N}]+/gu, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 60);
  return `${safe || "chat"}.md`;
}

export function save(name: string, content: string | Blob) {
  const url = URL.createObjectURL(typeof content === "string" ? new Blob([content], { type: "text/markdown" }) : content);
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

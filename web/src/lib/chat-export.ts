import type { FileOrigin, TraceRecord } from "@/api/types";
import { answerText, blocks, isIncomplete, NOT_CHECKED, NOT_FOUND, originWords, provenance, provenanceNotes, questionText, unsearchedNote, type ChatMessage } from "./chat";

const SHOWN = { model: NOT_CHECKED, checked: "Checked against your files", not_found: NOT_FOUND };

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

export function toMarkdown(title: string, messages: ChatMessage[], traces: Record<string, Cited | undefined>): string {
  const out = [`# ${title || "Untitled chat"}`];
  for (const m of messages) {
    if (m.role === "user") {
      out.push(`## ${new Date(m.created_at).toISOString().slice(0, 16).replace("T", " ")} UTC\n\n**You:** ${questionText(m)}`);
      continue;
    }
    if (m.answer_kind === "not_found" || isIncomplete(m)) {
      out.push(`**Lumen:** ${answerText(m)}`);
      continue;
    }
    const parts = blocks(m);
    const mixed = parts.some((b) => !b.unchecked) && parts.some((b) => b.unchecked);
    const text = parts.map((b) => (mixed && b.unchecked ? `*${NOT_CHECKED}:*\n\n${b.text}` : b.text)).join("\n\n");
    out.push(`**Lumen:** ${text}`);
    if (m.status !== "done") out.push("*This answer was not finished and not checked.*");
    else if (m.answer_kind && !mixed) out.push(`*${SHOWN[m.answer_kind]}*`);
    out.push(...provenanceNotes(m));
    const note = unsearchedNote(m);
    if (note) out.push(`*${note}*`);
    const sources = m.trace_ids.flatMap((id) => sourceLines(traces[id], text, provenance(m)?.origins));
    if (sources.length) out.push(`Sources:\n${sources.join("\n")}`);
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

export function save(name: string, content: string) {
  const url = URL.createObjectURL(new Blob([content], { type: "text/markdown" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

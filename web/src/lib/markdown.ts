import type { OutputKind, OutputVersion } from "@/api/types";
import { MARKDOWN_WORDS } from "@/text/markdown";

export const kindName: Record<OutputKind, string> = { document: "Document", table: "Table", checklist: "Checklist", code: "Code" };

export function checkNote({ checked, made_by }: OutputVersion): string {
  if (checked === "checked") return MARKDOWN_WORDS.checkedAgainstYourFiles;
  if (checked === "partly_checked") return MARKDOWN_WORDS.onlySomeSentencesWere;
  return made_by === "model" ? MARKDOWN_WORDS.writtenByTheAi : MARKDOWN_WORDS.lastChangedByHand;
}

export type TextBlock =
  | { type: "heading"; level: number; text: string }
  | { type: "table"; rows: string[][] }
  | { type: "list"; ordered: boolean; start?: number; indent?: number; items: { text: string; done?: boolean }[] }
  | { type: "paragraph"; text: string };

export interface Inline {
  text: string;
  style?: "strong" | "code";
}

const HEADING = /^(#{1,6})\s+(.+?)\s*#*$/;
const ITEM = /^(\s*)(?:[-*+]|(\d+)[.)])\s+(.*)$/;
const TICK = /^\[([ xX])\]\s*(.*)$/;
const DIVIDER = /^\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?$/;

function cells(row: string): string[] {
  return row
    .trim()
    .replace(/^\||(?<!\\)\|$/g, "")
    .split(/(?<!\\)\|/)
    .map((cell) => cell.trim().replaceAll("\\|", "|"));
}

export function textBlocks(text: string): TextBlock[] {
  const out: TextBlock[] = [];
  let open = false;
  for (const line of text.split("\n")) {
    const last = out.at(-1);
    if (!line.trim()) {
      open = false;
      continue;
    }
    const heading = HEADING.exec(line);
    const item = ITEM.exec(line);
    if (heading) {
      out.push({ type: "heading", level: heading[1]!.length, text: heading[2]! });
      open = false;
    } else if (line.trim().startsWith("|")) {
      if (open && last?.type === "table") {
        if (last.rows.length > 1 || !DIVIDER.test(line.trim())) last.rows.push(cells(line));
      } else out.push({ type: "table", rows: [cells(line)] });
      open = true;
    } else if (item) {
      const ordered = item[2] !== undefined;
      const indent = Math.min(4, Math.floor(item[1]!.replaceAll("\t", "  ").length / 2));
      const tick = TICK.exec(item[3]!);
      const entry = tick ? { text: tick[2]!, done: tick[1] !== " " } : { text: item[3]! };
      if (last?.type === "list" && last.ordered === ordered && (last.indent ?? 0) === indent) last.items.push(entry);
      else {
        const start = ordered ? Number(item[2]) : 1;
        out.push({ type: "list", ordered, ...(start !== 1 && { start }), ...(indent > 0 && { indent }), items: [entry] });
      }
      open = true;
    } else if (open && last?.type === "paragraph") last.text += `\n${line}`;
    else if (open && last?.type === "list") last.items.at(-1)!.text += ` ${line.trim()}`;
    else {
      out.push({ type: "paragraph", text: line });
      open = true;
    }
  }
  return out;
}

export function ticked(text: string, index: number, done: boolean): string {
  let fenced = false;
  let seen = -1;
  return text
    .split("\n")
    .map((line) => {
      if (/^[ \t]*```/.test(line)) fenced = !fenced;
      const item = fenced ? null : ITEM.exec(line.replace(/\r$/, ""));
      if (!item || !TICK.test(item[3]!) || ++seen !== index) return line;
      return line.replace(/\[[ xX]\]/, done ? "[x]" : "[ ]");
    })
    .join("\n");
}

export function inline(text: string): Inline[] {
  const out: Inline[] = [];
  let cursor = 0;
  for (const m of text.matchAll(/\*\*(\S(?:.*?\S)?)\*\*|`([^`\n]+)`/g)) {
    if (m.index > cursor) out.push({ text: text.slice(cursor, m.index) });
    out.push(m[1] !== undefined ? { text: m[1], style: "strong" } : { text: m[2]!, style: "code" });
    cursor = m.index + m[0].length;
  }
  if (cursor < text.length) out.push({ text: text.slice(cursor) });
  return out;
}

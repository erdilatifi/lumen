import type { OutputKind, OutputVersion } from "@/api/types";
import { pieces } from "@/lib/chat";

export const KIND_LABEL: Record<OutputKind, string> = { document: "Document", table: "Table", checklist: "Checklist", code: "Code" };

export const QUESTION_LIMIT = 2000;

export const TITLE_LIMIT = 200;

export type Block =
  | { is: "heading"; level: number; text: string }
  | { is: "paragraph"; text: string }
  | { is: "list"; ordered: boolean; items: string[] }
  | { is: "table"; rows: string[][] }
  | { is: "code"; language: string; code: string };

export function cells(row: string): string[] {
  const inner = row.trim().replace(/^\|/, "").replace(/(?<!\\)\|$/, "");
  return inner.split(/(?<!\\)\|/).map((cell) => cell.replace(/\\\|/g, "|").trim());
}

const divides = (row: string[]) => row.every((cell) => cell.includes("-") && /^[-:]+$/.test(cell));

export function tableRows(lines: string[]): string[][] {
  return lines.map(cells).filter((row, i) => i !== 1 || !divides(row));
}

const HEADING = /^(#{1,6})\s+(.*)$/;
const BULLET = /^\s*[-*]\s+(.*)$/;
const NUMBERED = /^\s*\d+[.)]\s+(.*)$/;

function prose(text: string): Block[] {
  const out: Block[] = [];
  const lines = text.split("\n");
  let i = 0;
  const run = (of: (line: string) => boolean) => {
    const start = i;
    while (i < lines.length && of(lines[i]!)) i += 1;
    return lines.slice(start, i);
  };
  const row = (line: string) => line.trim().startsWith("|");
  const starts = (line: string) => !line.trim() || HEADING.test(line) || BULLET.test(line) || NUMBERED.test(line) || row(line);
  while (i < lines.length) {
    const line = lines[i]!;
    const heading = HEADING.exec(line);
    if (!line.trim()) i += 1;
    else if (heading) {
      out.push({ is: "heading", level: heading[1]!.length, text: heading[2]!.trim() });
      i += 1;
    } else if (row(line)) out.push({ is: "table", rows: tableRows(run(row)) });
    else if (BULLET.test(line)) out.push({ is: "list", ordered: false, items: run((l) => BULLET.test(l)).map((l) => BULLET.exec(l)![1]!) });
    else if (NUMBERED.test(line)) out.push({ is: "list", ordered: true, items: run((l) => NUMBERED.test(l)).map((l) => NUMBERED.exec(l)![1]!) });
    else out.push({ is: "paragraph", text: run((l) => !starts(l)).join("\n") });
  }
  return out;
}

export function blocksOf(text: string): Block[] {
  return pieces(text.replace(/\r\n/g, "\n")).flatMap((p) => ("code" in p ? [{ is: "code" as const, language: p.language, code: p.code }] : prose(p.prose)));
}

const ITEM = /^(\s*[-*]\s*\[)([ xX])(\]\s*)(.*)$/;

export type Line = { item: false; text: string } | { item: true; line: number; done: boolean; text: string };

export function checklist(text: string): Line[] {
  return text.split("\n").map((raw, line) => {
    const found = ITEM.exec(raw.replace(/\r$/, ""));
    return found ? { item: true, line, done: found[2] !== " ", text: found[4]!.trim() } : { item: false, text: raw };
  });
}

export function ticked(text: string, line: number, done: boolean): string {
  return text
    .split("\n")
    .map((raw, i) => (i === line ? raw.replace(/^(\s*[-*]\s*\[)[ xX]\]/, `$1${done ? "x" : " "}]`) : raw))
    .join("\n");
}

export const madeBy = (version: OutputVersion) => (version.made_by === "model" ? "Lumen" : "You");

export function changeRequest(instruction: string, title: string, content: string): string | null {
  const longest = Math.max(2, ...Array.from(content.matchAll(/`+/g), (run) => run[0].length));
  const fence = "`".repeat(longest + 1);
  const asked = `${instruction.trim()}\n\nGive the whole new text of "${title}". This is the current text:\n${fence}\n${content}\n${fence}`;
  return Array.from(asked).length > QUESTION_LIMIT ? null : asked;
}

export const titleFrom = (text: string) => {
  const first = text.split("\n").map((l) => l.replace(/^[#>*\-\s|]+/, "").replace(/\[S\d+\]/g, "").trim()).find(Boolean) ?? "";
  return Array.from(first).slice(0, 80).join("");
};

const EXTENSION = { markdown: "md", word: "docx", csv: "csv" } as const;

export function download(title: string, format: keyof typeof EXTENSION, content: Blob) {
  const safe = title.replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-+|-+$/g, "").slice(0, 60);
  const url = URL.createObjectURL(content);
  const link = document.createElement("a");
  link.href = url;
  link.download = `${safe || "result"}.${EXTENSION[format]}`;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

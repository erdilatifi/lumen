import { CopyButton } from "@/components/conversation/copy-button";
import type { OutputKind } from "@/api/types";
import { blocksOf, checklist, type Block } from "@/lib/output";

function inline(text: string) {
  return text.split(/(\*\*[^*\n]+\*\*)/).map((part, i) => (part.startsWith("**") && part.endsWith("**") && part.length > 4 ? <strong key={i}>{part.slice(2, -2)}</strong> : part));
}

function Code({ code, language }: { code: string; language: string }) {
  return (
    <figure className="border border-line bg-surface">
      <figcaption className="flex items-center justify-between border-b border-line pl-3">
        <span className="font-mono text-[11px] text-faint">{language || "code"}</span>
        <CopyButton text={code} />
      </figcaption>
      <pre tabIndex={0} className="overflow-x-auto p-3 font-mono text-xs leading-5">{code}</pre>
    </figure>
  );
}

function Shown({ block }: { block: Block }) {
  if (block.is === "heading") {
    const Tag = block.level <= 1 ? "h3" : block.level === 2 ? "h4" : "h5";
    return <Tag className={block.level <= 1 ? "text-lg font-medium" : "text-base font-medium"}>{inline(block.text)}</Tag>;
  }
  if (block.is === "paragraph") return <p className="whitespace-pre-wrap">{inline(block.text)}</p>;
  if (block.is === "list") {
    const Tag = block.ordered ? "ol" : "ul";
    return (
      <Tag className={block.ordered ? "list-decimal space-y-1 pl-6" : "list-disc space-y-1 pl-6"}>
        {block.items.map((item, i) => <li key={i}>{inline(item)}</li>)}
      </Tag>
    );
  }
  if (block.is === "code") return <Code code={block.code} language={block.language} />;
  const [head = [], ...rows] = block.rows;
  return (
    <div className="overflow-x-auto" tabIndex={0}>
      <table className="w-full border-collapse text-left text-sm">
        <thead>
          <tr>{head.map((cell, i) => <th key={i} scope="col" className="border border-line-strong px-2 py-1 font-medium">{inline(cell)}</th>)}</tr>
        </thead>
        <tbody>
          {rows.map((row, i) => (
            <tr key={i}>{row.map((cell, j) => <td key={j} className="border border-line px-2 py-1 align-top">{inline(cell)}</td>)}</tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function OutputBody({ kind, content, busy, onTick }: { kind: OutputKind; content: string; busy?: boolean; onTick?: (line: number, done: boolean) => void }) {
  if (!content.trim()) return <p className="text-sm text-muted">This result is empty.</p>;
  if (kind === "code") return <Code code={content} language="" />;
  if (kind === "checklist") {
    return (
      <ul className="space-y-1.5 text-[15px] leading-7">
        {checklist(content).map((row, i) =>
          row.item ? (
            <li key={i}>
              <label className="flex items-start gap-2.5">
                <input type="checkbox" className="mt-1.5 accent-fg" checked={row.done} disabled={busy || !onTick} onChange={(e) => onTick?.(row.line, e.target.checked)} />
                <span className={row.done ? "text-muted line-through" : undefined}>{inline(row.text)}</span>
              </label>
            </li>
          ) : row.text.trim() ? (
            <li key={i} className="whitespace-pre-wrap">{inline(row.text.replace(/^#+\s*/, ""))}</li>
          ) : null,
        )}
      </ul>
    );
  }
  return (
    <div className="space-y-3 break-words text-[15px] leading-7">
      {blocksOf(content).map((block, i) => <Shown key={i} block={block} />)}
    </div>
  );
}

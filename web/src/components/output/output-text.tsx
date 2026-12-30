import { Square, SquareCheck } from "lucide-react";
import { CopyButton } from "@/components/conversation/copy-button";
import type { OutputKind } from "@/api/types";
import { pieces } from "@/lib/chat";
import { inline, textBlocks, type TextBlock } from "@/lib/markdown";

type Tick = (index: number, done: boolean) => void;
import { cn } from "@/lib/utils";
import { OUTPUT_TEXT_TEXT } from "@/text/output-text";

function Line({ text }: { text: string }) {
  return inline(text).map((part, i) =>
    part.style === "strong" ? (
      <strong key={i} className="font-semibold">{part.text}</strong>
    ) : part.style === "code" ? (
      <code key={i} className="bg-raised px-1 font-mono text-[0.9em]">{part.text}</code>
    ) : (
      part.text
    ),
  );
}

function Table({ rows }: { rows: string[][] }) {
  const [head, ...body] = rows;
  return (
    <div role="region" aria-label={OUTPUT_TEXT_TEXT.table} tabIndex={0} className="overflow-x-auto border border-line">
      <table className="w-full text-left text-sm">
        <thead className="border-b border-line-strong bg-raised/60">
          <tr>{head!.map((cell, i) => <th key={i} scope="col" className="min-w-32 px-3 py-2 align-top font-medium"><Line text={cell} /></th>)}</tr>
        </thead>
        <tbody className="divide-y divide-line">
          {body.map((row, i) => (
            <tr key={i}>{row.map((cell, j) => <td key={j} className="px-3 py-2 align-top text-muted"><Line text={cell} /></td>)}</tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function Box({ done }: { done: boolean }) {
  return done ? <SquareCheck aria-hidden className="size-4" /> : <Square aria-hidden className="size-4 text-faint" />;
}

function List({ ordered, start, indent = 0, items, first, onTick }: Extract<TextBlock, { type: "list" }> & { first: number; onTick?: Tick }) {
  const ticks = items.some((item) => item.done !== undefined);
  const Tag = ordered ? "ol" : "ul";
  return (
    <Tag {...(ordered && { start })} style={indent ? { marginLeft: `${indent * 1.25}rem` } : undefined} className={cn("space-y-1.5", !ticks && "pl-5", !ticks && (ordered ? "list-decimal" : "list-disc"))}>
      {items.map((item, i) => {
        const index = first + items.slice(0, i).filter((other) => other.done !== undefined).length;
        return item.done === undefined ? (
          <li key={i}><Line text={item.text} /></li>
        ) : (
          <li key={i} className="flex items-start gap-2.5">
            {onTick ? (
              <button type="button" role="checkbox" aria-checked={item.done} aria-label={item.text} className="mt-1 shrink-0" onClick={() => onTick(index, !item.done)}>
                <Box done={item.done} />
              </button>
            ) : (
              <span role="img" aria-label={item.done ? OUTPUT_TEXT_TEXT.done : OUTPUT_TEXT_TEXT.open} className="mt-1 shrink-0"><Box done={item.done} /></span>
            )}
            <span className={cn(item.done && "text-muted line-through")}><Line text={item.text} /></span>
          </li>
        );
      })}
    </Tag>
  );
}

function Block({ block, first, onTick }: { block: TextBlock; first: number; onTick?: Tick }) {
  switch (block.type) {
    case "heading": {
      const Tag = block.level < 3 ? "h2" : "h3";
      return <Tag className={cn("pt-2 font-semibold", block.level === 1 ? "text-xl" : block.level === 2 ? "text-base" : "text-sm")}><Line text={block.text} /></Tag>;
    }
    case "table":
      return <Table rows={block.rows} />;
    case "list":
      return <List {...block} first={first} onTick={onTick} />;
    case "paragraph":
      return <p className="whitespace-pre-line"><Line text={block.text} /></p>;
  }
}

const ticks = (block: TextBlock) => (block.type === "list" ? block.items.filter((item) => item.done !== undefined).length : 0);

export function OutputBody({ kind, text, onTick }: { kind: OutputKind; text: string; onTick?: Tick }) {
  const parts = (kind === "code" ? [{ code: text, language: "" }] : pieces(text)).map((part) => ("code" in part ? part : { blocks: textBlocks(part.prose) }));
  const all = parts.flatMap((part) => ("blocks" in part ? part.blocks : []));
  const first = new Map(all.map((block, i) => [block, all.slice(0, i).reduce((sum, earlier) => sum + ticks(earlier), 0)]));
  return (
    <div className="space-y-3 break-words text-[0.9375rem] leading-7">
      {parts.map((part, i) =>
        "code" in part ? (
          <figure key={i} className="border border-line bg-surface">
            <figcaption className="flex items-center justify-between border-b border-line pl-3">
              <span className="font-mono text-[0.6875rem] text-faint">{part.language || "code"}</span>
              <CopyButton text={part.code} />
            </figcaption>
            <pre tabIndex={0} className="overflow-x-auto p-3 font-mono text-xs leading-5">{part.code}</pre>
          </figure>
        ) : (
          part.blocks.map((block, j) => <Block key={`${i}-${j}`} block={block} first={first.get(block)!} onTick={onTick} />)
        ),
      )}
    </div>
  );
}

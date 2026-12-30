import { useMemo, useState } from "react";
import type { Chunk } from "@/api/types";
import { cn } from "@/lib/utils";
import { CHUNK_VIEWER_TEXT } from "@/text/chunk-viewer";

interface Segment {
  start: number;
  end: number;
  chunks: number[];
}

function segments(length: number, chunks: Chunk[]): Segment[] {
  const cuts = new Set<number>([0, length]);
  chunks.forEach((c) => (cuts.add(c.start), cuts.add(c.end)));
  const points = [...cuts].filter((p) => p >= 0 && p <= length).sort((a, b) => a - b);
  const out: Segment[] = [];
  for (let i = 0; i + 1 < points.length; i++) {
    const start = points[i]!;
    const end = points[i + 1]!;
    if (end <= start) continue;
    out.push({ start, end, chunks: chunks.filter((c) => c.start <= start && c.end >= end).map((c) => c.ordinal) });
  }
  return out;
}

export function ChunkViewer({ text, chunks, highlight }: { text: string; chunks: Chunk[]; highlight?: { start: number; end: number } | null }) {
  const chars = useMemo(() => Array.from(text), [text]);
  const parts = useMemo(() => segments(chars.length, chunks), [chars.length, chunks]);
  const [hover, setHover] = useState<number | null>(null);
  const byOrdinal = useMemo(() => new Map(chunks.map((c) => [c.ordinal, c])), [chunks]);
  const hovered = hover != null ? byOrdinal.get(hover) : undefined;

  return (
    <div className="grid gap-4 lg:grid-cols-[1fr_220px]">
      <pre className="max-h-[65vh] overflow-auto whitespace-pre-wrap rounded-lg border border-line bg-bg p-4 font-mono text-[0.75rem] leading-6">
        {parts.map((s) => {
          const ordinal = s.chunks[0];
          const overlap = s.chunks.length > 1;
          const isHover = hover != null && s.chunks.includes(hover);
          const inGold = highlight && s.start < highlight.end && s.end > highlight.start;
          return (
            <span
              key={s.start}
              onMouseEnter={() => ordinal != null && setHover(s.chunks[s.chunks.length - 1] ?? ordinal)}
              onMouseLeave={() => setHover(null)}
              className={cn(
                "transition-colors",
                ordinal == null ? "text-faint" : ordinal % 2 === 0 ? "bg-dense/[0.07]" : "bg-keyword/[0.07]",
                overlap && "bg-[repeating-linear-gradient(135deg,color-mix(in_oklab,var(--dense)_14%,transparent)_0_4px,color-mix(in_oklab,var(--keyword)_14%,transparent)_4px_8px)]",
                isHover && "bg-dense/25 text-fg",
                inGold && "outline outline-1 outline-supported/70",
              )}
            >
              {chars.slice(s.start, s.end).join("")}
            </span>
          );
        })}
      </pre>
      <div className="space-y-2 text-xs">
        <p className="text-muted">{CHUNK_VIEWER_TEXT.tintedBandsAlternateBy}</p>
        {hovered ? (
          <dl className="space-y-1 rounded-md border border-line p-3 font-mono">
            <div className="flex justify-between"><dt className="text-faint">{CHUNK_VIEWER_TEXT.chunk}</dt><dd>#{hovered.ordinal}</dd></div>
            <div className="flex justify-between"><dt className="text-faint">{CHUNK_VIEWER_TEXT.span}</dt><dd>{hovered.start}..{hovered.end}</dd></div>
            <div className="flex justify-between"><dt className="text-faint">{CHUNK_VIEWER_TEXT.tokens}</dt><dd>{hovered.tokens}</dd></div>
            <div className="pt-1 text-faint">{hovered.heading_path.join(" › ") || "no heading"}</div>
          </dl>
        ) : (
          <p className="text-faint">{CHUNK_VIEWER_TEXT.hoverTheTextTo}</p>
        )}
        <p className="text-faint">{CHUNK_VIEWER_TEXT.size(chunks.length, chars.length.toLocaleString())}</p>
      </div>
    </div>
  );
}

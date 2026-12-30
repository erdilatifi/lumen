import { useMemo, useState } from "react";
import type { Hit } from "@/api/types";
import { cn } from "@/lib/utils";
import { RANK_FLOW_TEXT } from "@/text/rank-flow";
import { RANK_FLOW_WORDS } from "@/text/rank-flow";

const COLUMNS = [
  { key: "dense", label: RANK_FLOW_WORDS.dense, color: "var(--dense)" },
  { key: "keyword", label: RANK_FLOW_WORDS.bm, color: "var(--keyword)" },
  { key: "fused", label: RANK_FLOW_WORDS.fusedRrf, color: "var(--fused)" },
  { key: "final", label: RANK_FLOW_WORDS.final, color: "var(--fused)" },
] as const;

type ColumnKey = (typeof COLUMNS)[number]["key"];

function rankIn(hit: Hit, key: ColumnKey): number | null {
  if (key === "dense") return hit.dense_rank ?? null;
  if (key === "keyword") return hit.keyword_rank ?? null;
  if (key === "fused") return hit.fused_rank;
  return hit.rank;
}

export function RankFlow({
  hits,
  limit = 15,
  stage = 3,
  onSelect,
  selected,
}: {
  hits: Hit[];
  limit?: number;
  stage?: number;
  onSelect?: (hit: Hit) => void;
  selected?: string | null;
}) {
  const [hover, setHover] = useState<string | null>(null);
  const rows = Math.min(limit, Math.max(1, hits.length));
  const width = 560;
  const rowH = 22;
  const top = 28;
  const height = top + rows * rowH + 8;
  const colX = (i: number) => 60 + i * ((width - 120) / (COLUMNS.length - 1));
  const y = (rank: number) => top + rank * rowH + rowH / 2;
  const visible = useMemo(
    () => hits.filter((h) => COLUMNS.some((c) => (rankIn(h, c.key) ?? Infinity) < rows)),
    [hits, rows],
  );
  const focus = hover ?? selected ?? null;

  return (
    <figure className="w-full">
      <svg viewBox={`0 0 ${width} ${height}`} className="w-full" role="img" aria-label={RANK_FLOW_TEXT.howEachChunksRank}>
        {COLUMNS.map((c, i) => (
          <g key={c.key} opacity={i <= stage ? 1 : 0.25}>
            <text x={colX(i)} y={14} textAnchor="middle" className="fill-[var(--muted)] font-mono text-[0.625rem]">
              {c.label}
            </text>
            <line x1={colX(i)} x2={colX(i)} y1={top - 4} y2={height - 4} stroke="var(--line)" />
          </g>
        ))}
        {Array.from({ length: rows }, (_, r) => (
          <text key={r} x={8} y={y(r) + 3} className="fill-[var(--faint)] font-mono text-[0.5625rem]">
            #{r + 1}
          </text>
        ))}
        {visible.map((hit) => {
          const points = COLUMNS.map((c, i) => ({ i, r: rankIn(hit, c.key) })).filter(
            (p): p is { i: number; r: number } => p.r != null && p.r < rows && p.i <= stage,
          );
          const id = hit.chunk.id;
          const dim = focus != null && focus !== id;
          const color = hit.in_context ? "var(--fused)" : hit.dense_rank != null && hit.keyword_rank == null ? "var(--dense)" : hit.keyword_rank != null && hit.dense_rank == null ? "var(--keyword)" : "var(--muted)";
          const path = points.map((p, k) => `${k ? "L" : "M"}${colX(p.i)},${y(p.r)}`).join(" ");
          return (
            <g
              key={id}
              opacity={dim ? 0.15 : 1}
              className={cn(onSelect && "cursor-pointer")}
              onMouseEnter={() => setHover(id)}
              onMouseLeave={() => setHover(null)}
              onClick={() => onSelect?.(hit)}
            >
              <title>{`${hit.document_uri} · ${hit.chunk.heading_path.join(" › ")}`}</title>
              {points.length > 1 && (
                <path d={path} fill="none" stroke={color} strokeWidth={hit.in_context ? 1.6 : 1} strokeOpacity={hit.in_context ? 0.9 : 0.5} />
              )}
              {points.map((p) => (
                <circle
                  key={p.i}
                  cx={colX(p.i)}
                  cy={y(p.r)}
                  r={hit.in_context && p.i >= 2 ? 4 : 3}
                  fill={p.i === 0 ? "var(--dense)" : p.i === 1 ? "var(--keyword)" : hit.in_context ? "var(--fused)" : "var(--surface)"}
                  stroke={p.i >= 2 ? "var(--fused)" : "none"}
                  strokeWidth={1}
                />
              ))}
            </g>
          );
        })}
      </svg>
      <figcaption className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-[0.6875rem] text-muted">
        <span><span className="mr-1 inline-block size-2 rounded-full bg-dense" />{RANK_FLOW_TEXT.denseRank}</span>
        <span><span className="mr-1 inline-block size-2 rounded-full bg-keyword" />{RANK_FLOW_TEXT.bm25Rank}</span>
        <span><span className="mr-1 inline-block size-2 rounded-full bg-fused" />{RANK_FLOW_TEXT.inThePackedContext}</span>
        <span>{RANK_FLOW_TEXT.hollowRetrievedButNot}</span>
      </figcaption>
    </figure>
  );
}

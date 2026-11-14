import type { StageTimings } from "@/api/types";
import { formatMs } from "@/lib/utils";

interface Bar {
  label: string;
  start: number;
  ms: number;
  color: string;
  dashed?: boolean;
  budget?: number;
}

export function bars(t: StageTimings): Bar[] {
  const retrieval = Math.max(t.embed_ms + t.dense_ms, t.keyword_ms);
  const afterFusion = retrieval + t.fusion_ms;
  const afterRerank = afterFusion + t.rerank_ms;
  const afterPack = afterRerank + t.pack_ms;
  const out: Bar[] = [
    { label: "Embed query", start: 0, ms: t.embed_ms, color: "var(--dense)", budget: 15 },
    { label: "Dense search", start: t.embed_ms, ms: t.dense_ms, color: "var(--dense)", budget: 10 },
    { label: "BM25", start: 0, ms: t.keyword_ms, color: "var(--keyword)", budget: 5 },
    { label: "Fusion", start: retrieval, ms: t.fusion_ms, color: "var(--fused)", budget: 2 },
  ];
  if (t.rerank_ms > 0) out.push({ label: "Rerank", start: afterFusion, ms: t.rerank_ms, color: "var(--fused)", budget: 250 });
  out.push({ label: "Pack", start: afterRerank, ms: t.pack_ms, color: "var(--fused)" });
  if (t.generate_ms > 0) {
    out.push({ label: "First token", start: afterPack, ms: t.first_token_ms, color: "var(--muted)" });
    out.push({ label: "Generate", start: afterPack, ms: t.generate_ms, color: "var(--muted)" });
  }
  if (t.verify_ms > 0) out.push({ label: "Verify (trails)", start: afterPack, ms: t.verify_ms, color: "var(--supported)", dashed: true });
  return out;
}

export function Waterfall({ timings }: { timings: StageTimings }) {
  const items = bars(timings);
  const total = Math.max(timings.total_ms, ...items.map((b) => b.start + b.ms), 1);
  return (
    <div className="space-y-1.5" role="table" aria-label="Stage timings">
      {items.map((b) => {
        const over = b.budget != null && b.ms > b.budget;
        return (
          <div key={b.label} role="row" className="grid grid-cols-[110px_1fr_70px] items-center gap-3 text-xs">
            <span role="cell" className="truncate text-muted">{b.label}</span>
            <div role="cell" className="relative h-3 rounded-sm bg-raised">
              <div
                className="absolute top-0 h-full rounded-sm"
                style={{
                  left: `${(b.start / total) * 100}%`,
                  width: `max(2px, ${(b.ms / total) * 100}%)`,
                  background: b.dashed ? `repeating-linear-gradient(90deg, ${b.color} 0 4px, transparent 4px 7px)` : b.color,
                  opacity: 0.85,
                }}
              />
            </div>
            <span role="cell" className={`tabular text-right font-mono ${over ? "text-unsupported" : "text-muted"}`} title={b.budget ? `budget ${b.budget} ms (p95)` : undefined}>
              {formatMs(b.ms)}
            </span>
          </div>
        );
      })}
      <p className="pt-1 text-[11px] text-faint">
        Total {formatMs(timings.total_ms)}. BM25 runs alongside embedding and dense search; verification trails the stream and is off the critical path. Red values exceed the stage budget.
      </p>
    </div>
  );
}

import type { StageTimings } from "@/api/types";
import { formatMs } from "@/lib/utils";
import { WATERFALL_TEXT } from "@/text/waterfall";
import { WATERFALL_WORDS } from "@/text/waterfall";

interface Bar {
  label: string;
  start: number;
  ms: number;
  color: string;
  dashed?: boolean;
  budget?: number;
}

function bars(t: StageTimings): Bar[] {
  const retrieval = Math.max(t.embed_ms + t.dense_ms, t.keyword_ms);
  const afterFusion = retrieval + t.fusion_ms;
  const afterRerank = afterFusion + t.rerank_ms;
  const afterPack = afterRerank + t.pack_ms;
  const out: Bar[] = [
    { label: WATERFALL_WORDS.embedQuery, start: 0, ms: t.embed_ms, color: "var(--dense)", budget: 15 },
    { label: WATERFALL_WORDS.denseSearch, start: t.embed_ms, ms: t.dense_ms, color: "var(--dense)", budget: 10 },
    { label: WATERFALL_WORDS.bm, start: 0, ms: t.keyword_ms, color: "var(--keyword)", budget: 5 },
    { label: WATERFALL_WORDS.fusion, start: retrieval, ms: t.fusion_ms, color: "var(--fused)", budget: 2 },
  ];
  if (t.rerank_ms > 0) out.push({ label: WATERFALL_WORDS.rerank, start: afterFusion, ms: t.rerank_ms, color: "var(--fused)", budget: 250 });
  out.push({ label: WATERFALL_WORDS.pack, start: afterRerank, ms: t.pack_ms, color: "var(--fused)" });
  if (t.generate_ms > 0) {
    out.push({ label: WATERFALL_WORDS.firstToken, start: afterPack, ms: t.first_token_ms, color: "var(--muted)" });
    out.push({ label: WATERFALL_WORDS.generate, start: afterPack, ms: t.generate_ms, color: "var(--muted)" });
  }
  if (t.verify_ms > 0) out.push({ label: WATERFALL_WORDS.verifyTrails, start: afterPack, ms: t.verify_ms, color: "var(--supported)", dashed: true });
  return out;
}

export function Waterfall({ timings }: { timings: StageTimings }) {
  const items = bars(timings);
  const total = Math.max(timings.total_ms, ...items.map((b) => b.start + b.ms), 1);
  return (
    <div className="space-y-1.5" role="table" aria-label={WATERFALL_TEXT.stageTimings}>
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
            <span role="cell" className={`tabular text-right font-mono ${over ? "text-unsupported" : "text-muted"}`} title={b.budget ? WATERFALL_TEXT.budget(b.budget) : undefined}>
              {formatMs(b.ms)}
            </span>
          </div>
        );
      })}
      <p className="pt-1 text-[0.6875rem] text-faint">
        {WATERFALL_TEXT.total(formatMs(timings.total_ms))}
      </p>
    </div>
  );
}

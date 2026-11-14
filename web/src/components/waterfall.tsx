import { useState } from "react";
import type { StageTimings } from "@/api/types";
import { stageBars, stageTotal } from "@/components/charts/scales";
import { StageDial } from "@/components/charts/stage-dial";
import { cn, formatMs } from "@/lib/utils";

export function Waterfall({ timings }: { timings: StageTimings }) {
  const items = stageBars(timings);
  const total = stageTotal(timings, items);
  const [active, setActive] = useState<number | null>(null);
  return (
    <div className="space-y-3">
      <div className="flex flex-col items-center gap-5 sm:flex-row sm:items-center">
        <StageDial items={items} total={total} active={active} onActive={setActive} className="size-44 sm:size-52" />
        <div className="w-full min-w-0 space-y-1.5" role="table" aria-label="Stage timings">
          {items.map((b, i) => {
            const over = b.budget != null && b.ms > b.budget;
            return (
              <div
                key={b.label}
                role="row"
                onMouseEnter={() => setActive(i)}
                onMouseLeave={() => setActive(null)}
                className={cn("grid grid-cols-[104px_1fr_64px] items-center gap-3 rounded-sm px-1 text-xs transition-colors", active === i && "bg-raised")}
              >
                <span role="cell" className="flex items-center gap-1.5 truncate text-muted">
                  <span aria-hidden className="h-0.5 w-2.5 shrink-0 rounded-full" style={{ background: b.color }} />
                  {b.label}
                </span>
                <div role="cell" className="relative h-2 rounded-full bg-raised">
                  <div
                    className="viz-move absolute top-0 h-full rounded-full"
                    style={{
                      left: `${(b.start / total) * 100}%`,
                      width: `max(3px, ${(b.ms / total) * 100}%)`,
                      background: b.dashed ? `repeating-linear-gradient(90deg, ${b.color} 0 4px, transparent 4px 7px)` : b.color,
                      boxShadow: b.dashed ? undefined : `0 0 6px ${b.color}`,
                    }}
                  />
                </div>
                <span role="cell" className={`tabular text-right font-mono ${over ? "text-unsupported" : "text-muted"}`} title={b.budget ? `budget ${b.budget} ms (p95)` : undefined}>
                  {formatMs(b.ms)}
                  {over && " ▲"}
                </span>
              </div>
            );
          })}
        </div>
      </div>
      <p className="text-[11px] text-faint">
        Total {formatMs(timings.total_ms)}. On the dial, angle is time from the start of the request and each ring is one stage. BM25 runs alongside embedding and dense search; verification trails the stream and is off the critical path. ▲ marks a value over its stage budget.
      </p>
    </div>
  );
}

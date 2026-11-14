import { useState } from "react";
import type { RunResult } from "@/api/types";
import { formatMs, formatScore } from "@/lib/utils";
import { niceTicks } from "./scales";
import { ChartTip } from "./tip";

const W = 640;
const ROW = 26;
const PAD = { l: 170, r: 64, t: 26, b: 30 };

export function ForestPlot({ results, metric, label }: { results: RunResult[]; metric: string; label: string }) {
  const [hover, setHover] = useState<string | null>(null);
  const rows = [...results].sort((a, b) => (b.metrics[metric] ?? 0) - (a.metrics[metric] ?? 0));
  if (!rows.length) return null;
  const best = rows[0]!;
  const H = PAD.t + rows.length * ROW + PAD.b;
  const values = rows.flatMap((r) => [r.intervals[metric]?.low ?? r.metrics[metric] ?? 0, r.intervals[metric]?.high ?? r.metrics[metric] ?? 0]);
  const lo = Math.max(0, Math.min(...values) - 0.04);
  const hi = Math.min(1, Math.max(...values) + 0.04);
  const sx = (v: number) => PAD.l + ((v - lo) / (hi - lo || 1)) * (W - PAD.l - PAD.r);
  const bestLow = best.intervals[metric]?.low;
  const order = new Map(results.map((r) => [r.id, rows.indexOf(r)]));
  const active = rows.find((r) => r.id === hover);

  return (
    <figure className="overflow-x-auto overscroll-x-contain sm:overflow-visible">
      <div className="relative min-w-[520px] sm:min-w-0">
        <svg viewBox={`0 0 ${W} ${H}`} className="w-full overflow-visible" role="img" aria-label={`${label} by configuration with bootstrap 95% intervals, best first`}>
          {niceTicks(lo, hi, 5).map((t) => (
            <g key={t}>
              <line x1={sx(t)} x2={sx(t)} y1={PAD.t - 6} y2={H - PAD.b} stroke="var(--line)" />
              <text x={sx(t)} y={H - PAD.b + 14} textAnchor="middle" className="fill-[var(--faint)] font-mono text-[10px]">{t.toFixed(2)}</text>
            </g>
          ))}
          <text x={(W + PAD.l - PAD.r) / 2} y={14} textAnchor="middle" className="fill-[var(--muted)] text-[11px]">{label} → better</text>
          {bestLow != null && (
            <g>
              <rect className="viz-move" x={sx(bestLow)} y={PAD.t - 6} width={Math.max(0, W - PAD.r - sx(bestLow))} height={rows.length * ROW + 6} fill="var(--dense)" fillOpacity={0.06} />
              <line className="viz-move" x1={sx(bestLow)} x2={sx(bestLow)} y1={PAD.t - 6} y2={H - PAD.b} stroke="var(--dense)" strokeOpacity={0.5} />
            </g>
          )}
          {results.map((r) => {
            const i = order.get(r.id) ?? 0;
            const v = r.metrics[metric] ?? 0;
            const iv = r.intervals[metric];
            const y = PAD.t + i * ROW + ROW / 2;
            const isBest = r === best;
            const overlaps = !isBest && iv && bestLow != null && iv.high >= bestLow;
            const on = hover === r.id;
            return (
              <g
                key={r.id}
                className="viz-move outline-none"
                style={{ transform: `translateY(${y}px)` }}
                tabIndex={0}
                role="button"
                aria-label={`${r.config_name}: ${formatScore(v)}${iv ? `, interval ${formatScore(iv.low, 2)} to ${formatScore(iv.high, 2)}` : ""}`}
                onMouseEnter={() => setHover(r.id)}
                onMouseLeave={() => setHover(null)}
                onFocus={() => setHover(r.id)}
                onBlur={() => setHover(null)}
              >
                <rect x={0} y={-ROW / 2} width={W} height={ROW} fill={on ? "var(--raised)" : "transparent"} fillOpacity={0.6} />
                <text x={PAD.l - 10} y={4} textAnchor="end" className={`font-mono text-[11px] ${isBest ? "fill-[var(--fg)]" : "fill-[var(--muted)]"}`}>
                  {r.config_name.length > 24 ? `${r.config_name.slice(0, 23)}…` : r.config_name}
                </text>
                {iv && <line className="viz-move" x1={sx(iv.low)} x2={sx(iv.high)} y1={0} y2={0} stroke={isBest ? "var(--dense)" : overlaps ? "var(--muted)" : "var(--line-strong)"} strokeWidth={2} strokeLinecap="round" />}
                <circle className="viz-move" cx={sx(v)} cy={0} r={isBest || on ? 5.5 : 4.5} fill={isBest ? "var(--dense)" : "var(--fg)"} stroke="var(--bg)" strokeWidth={2} />
                <text x={W - PAD.r + 8} y={4} className="tabular fill-[var(--fg)] font-mono text-[11px]">{formatScore(v)}</text>
              </g>
            );
          })}
        </svg>
        {active && (
          <ChartTip
            x={sx(active.metrics[metric] ?? 0)}
            y={PAD.t + (order.get(active.id) ?? 0) * ROW + ROW / 2}
            width={W}
            height={H}
            title={active.config_name}
            rows={[
              { key: "v", value: formatScore(active.metrics[metric]), label, color: "var(--dense)" },
              ...(active.intervals[metric] ? [{ key: "i", value: `${formatScore(active.intervals[metric]!.low, 3)}–${formatScore(active.intervals[metric]!.high, 3)}`, label: `95% interval, n=${active.intervals[metric]!.n}` }] : []),
              { key: "p", value: formatMs(active.latency_p95_ms), label: "p95 latency" },
            ]}
          />
        )}
      </div>
      <figcaption className="sticky left-0 mt-1 text-xs text-muted">
        Dots are point estimates, bars bootstrap 95% intervals. The shaded band starts at the best configuration's lower bound: a bar reaching into it is not shown to be worse.
      </figcaption>
    </figure>
  );
}

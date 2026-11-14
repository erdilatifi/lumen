import { useState } from "react";
import type { FrontierPoint } from "@/api/types";
import { formatMs } from "@/lib/utils";
import { niceTicks } from "./scales";
import { ChartTip } from "./tip";

const W = 640;
const H = 320;
const PAD = { l: 52, r: 20, t: 18, b: 42 };
const LOG_TICKS = [0.3, 1, 3, 10, 30, 100, 300, 1000, 3000, 10000, 30000];

export function ParetoChart({ points, metric }: { points: FrontierPoint[]; metric: string }) {
  const [hover, setHover] = useState<string | null>(null);
  if (!points.length) return null;
  const lat = points.map((p) => Math.max(p.latency_ms, 0.1));
  const minX = Math.log10(Math.min(...lat) * 0.7);
  const maxX = Math.log10(Math.max(...lat) * 1.4);
  const qs = points.flatMap((p) => [p.quality_low ?? p.quality, p.quality_high ?? p.quality]);
  const minY = Math.max(0, Math.min(...qs) - 0.05);
  const maxY = Math.min(1, Math.max(...qs) + 0.05);
  const sx = (ms: number) => PAD.l + ((Math.log10(Math.max(ms, 0.1)) - minX) / (maxX - minX || 1)) * (W - PAD.l - PAD.r);
  const sy = (q: number) => H - PAD.b - ((q - minY) / (maxY - minY || 1)) * (H - PAD.t - PAD.b);
  const frontier = points.filter((p) => p.on_frontier).sort((a, b) => a.latency_ms - b.latency_ms);
  const yticks = niceTicks(minY, maxY, 5);
  const xticks = LOG_TICKS.filter((t) => Math.log10(t) >= minX && Math.log10(t) <= maxX);
  const label = metric.replace(/_/g, " ");
  const active = points.find((p) => p.config_name === hover);
  const steps = frontier.flatMap((p, i) => (i ? [`H${sx(p.latency_ms)}`, `V${sy(p.quality)}`] : [`M${sx(p.latency_ms)},${sy(p.quality)}`]));

  return (
    <figure className="overflow-x-auto overscroll-x-contain sm:overflow-visible">
      <div className="relative min-w-[480px] sm:min-w-0">
        <svg viewBox={`0 0 ${W} ${H}`} className="w-full overflow-visible" role="img" aria-label={`Pareto chart of ${label} against p95 latency`}>
          {yticks.map((t) => (
            <g key={t}>
              <line x1={PAD.l} x2={W - PAD.r} y1={sy(t)} y2={sy(t)} stroke="var(--line)" />
              <text x={PAD.l - 8} y={sy(t) + 3} textAnchor="end" className="fill-[var(--faint)] font-mono text-[10px]">{t.toFixed(2)}</text>
            </g>
          ))}
          {xticks.map((t) => (
            <g key={t}>
              <line x1={sx(t)} x2={sx(t)} y1={H - PAD.b} y2={H - PAD.b + 4} stroke="var(--line-strong)" />
              <text x={sx(t)} y={H - PAD.b + 16} textAnchor="middle" className="fill-[var(--faint)] font-mono text-[10px]">{formatMs(t)}</text>
            </g>
          ))}
          <text x={(W + PAD.l) / 2} y={H - 6} textAnchor="middle" className="fill-[var(--muted)] text-[11px]">p95 latency (log scale) → slower</text>
          <text x={14} y={(H - PAD.b) / 2} textAnchor="middle" transform={`rotate(-90 14 ${(H - PAD.b) / 2})`} className="fill-[var(--muted)] text-[11px]">{label} → better</text>
          {frontier.length > 1 && (
            <path d={steps.join(" ")} pathLength={1} fill="none" stroke="var(--dense)" strokeWidth={2} strokeLinejoin="round" className="viz-draw viz-glow text-dense" />
          )}
          {active && (
            <g className="pointer-events-none">
              <line x1={sx(active.latency_ms)} x2={sx(active.latency_ms)} y1={PAD.t} y2={H - PAD.b} stroke="var(--line-strong)" />
              <line x1={PAD.l} x2={W - PAD.r} y1={sy(active.quality)} y2={sy(active.quality)} stroke="var(--line-strong)" />
            </g>
          )}
          {points.map((p) => {
            const on = hover === p.config_name;
            const cx = sx(p.latency_ms);
            const cy = sy(p.quality);
            return (
              <g
                key={p.config_name}
                tabIndex={0}
                role="button"
                aria-label={`${p.config_name}: ${label} ${p.quality.toFixed(3)} at ${formatMs(p.latency_ms)}${p.on_frontier ? ", on the frontier" : ""}`}
                className="outline-none"
                onMouseEnter={() => setHover(p.config_name)}
                onMouseLeave={() => setHover(null)}
                onFocus={() => setHover(p.config_name)}
                onBlur={() => setHover(null)}
              >
                {p.quality_low != null && p.quality_high != null && (
                  <line className="viz-move" x1={cx} x2={cx} y1={sy(p.quality_low)} y2={sy(p.quality_high)} stroke={p.on_frontier ? "var(--dense)" : "var(--line-strong)"} strokeWidth={on ? 2 : 1} />
                )}
                <circle className="viz-move" cx={cx} cy={cy} r={14} fill="transparent" />
                <circle className="viz-move" cx={cx} cy={cy} r={on ? 6.5 : 5} fill={p.on_frontier ? "var(--dense)" : "var(--bg)"} stroke={p.on_frontier ? "var(--bg)" : "var(--muted)"} strokeWidth={2} />
                {p.on_frontier && (
                  <text className="viz-move pointer-events-none fill-[var(--fg)] font-mono text-[10px]" x={cx + 9} y={cy - 9}>
                    {p.config_name}
                  </text>
                )}
              </g>
            );
          })}
        </svg>
        {active && (
          <ChartTip
            x={sx(active.latency_ms)}
            y={sy(active.quality)}
            width={W}
            height={H}
            title={active.config_name}
            rows={[
              { key: "q", value: active.quality.toFixed(3), label: label, color: "var(--dense)" },
              ...(active.quality_low != null && active.quality_high != null
                ? [{ key: "ci", value: `${active.quality_low.toFixed(2)}–${active.quality_high.toFixed(2)}`, label: "95% interval" }]
                : []),
              { key: "ms", value: formatMs(active.latency_ms), label: "p95 latency" },
              { key: "f", value: active.on_frontier ? "yes" : "no", label: "on frontier" },
            ]}
          />
        )}
      </div>
      <figcaption className="sticky left-0 mt-1 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted">
        <span className="flex items-center gap-1.5">
          <span aria-hidden className="size-2.5 rounded-full bg-dense" /> on the Pareto frontier: no configuration is both better and faster
        </span>
        <span className="flex items-center gap-1.5">
          <span aria-hidden className="size-2.5 rounded-full border-2 border-muted" /> dominated
        </span>
        <span>Vertical bars are bootstrap 95% intervals.</span>
      </figcaption>
    </figure>
  );
}

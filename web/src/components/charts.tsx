import { useState } from "react";
import type { CurvePoint, FrontierPoint } from "@/api/types";
import { placeLabels } from "@/lib/labels";
import { formatMs } from "@/lib/utils";

export function IntervalBar({ value, low, high, max = 1 }: { value: number; low: number; high: number; max?: number }) {
  const x = (v: number) => `${Math.max(0, Math.min(100, (v / max) * 100))}%`;
  return (
    <div className="relative h-3 w-28" aria-hidden>
      <div className="absolute inset-y-[5px] left-0 right-0 rounded-full bg-raised" />
      <div className="absolute inset-y-[3px] rounded-full bg-dense/35" style={{ left: x(low), width: `calc(${x(high)} - ${x(low)})` }} />
      <div className="absolute inset-y-0 w-0.5 rounded-full bg-dense" style={{ left: x(value) }} />
    </div>
  );
}

export function ParetoChart({ points, metric }: { points: FrontierPoint[]; metric: string }) {
  const [hover, setHover] = useState<string | null>(null);
  if (!points.length) return null;
  const w = 640;
  const h = 320;
  const pad = { l: 52, r: 16, t: 16, b: 40 };
  const lat = points.map((p) => Math.max(p.latency_ms, 0.1));
  const minX = Math.log10(Math.min(...lat) * 0.8);
  const maxX = Math.log10(Math.max(...lat) * 1.25);
  const qs = points.flatMap((p) => [p.quality_low ?? p.quality, p.quality_high ?? p.quality]);
  const minY = Math.max(0, Math.min(...qs) - 0.05);
  const maxY = Math.min(1, Math.max(...qs) + 0.05);
  const sx = (ms: number) => pad.l + ((Math.log10(Math.max(ms, 0.1)) - minX) / (maxX - minX || 1)) * (w - pad.l - pad.r);
  const sy = (q: number) => h - pad.b - ((q - minY) / (maxY - minY || 1)) * (h - pad.t - pad.b);
  const frontier = points.filter((p) => p.on_frontier).sort((a, b) => a.latency_ms - b.latency_ms);
  const ticks = Array.from({ length: 5 }, (_, i) => minY + ((maxY - minY) * i) / 4);
  const xticks = [1, 3, 10, 30, 100, 300, 1000, 3000].filter((t) => Math.log10(t) >= minX && Math.log10(t) <= maxX);
  const anchor = (p: FrontierPoint) => ({ id: p.config_name, x: sx(p.latency_ms), y: sy(p.quality), text: p.config_name });
  const labels = placeLabels([...frontier].sort((a, b) => b.quality - a.quality).map(anchor), w, h - pad.b);
  const active = points.find((p) => p.config_name === hover);
  const activeLabel = active && (labels.find((l) => l.id === active.config_name) ?? placeLabels([anchor(active)], w, h - pad.b)[0]);

  return (
    <figure>
      <svg viewBox={`0 0 ${w} ${h}`} className="w-full" role="img" aria-label={`Pareto chart of ${metric} against p95 latency`}>
        {ticks.map((t) => (
          <g key={t}>
            <line x1={pad.l} x2={w - pad.r} y1={sy(t)} y2={sy(t)} stroke="var(--line)" />
            <text x={pad.l - 8} y={sy(t) + 3} textAnchor="end" className="fill-[var(--faint)] font-mono text-[0.625rem]">{t.toFixed(2)}</text>
          </g>
        ))}
        {xticks.map((t) => (
          <text key={t} x={sx(t)} y={h - pad.b + 16} textAnchor="middle" className="fill-[var(--faint)] font-mono text-[0.625rem]">{formatMs(t)}</text>
        ))}
        <text x={(w + pad.l) / 2} y={h - 6} textAnchor="middle" className="fill-[var(--muted)] text-[0.6875rem]">p95 latency (log scale)</text>
        <text x={14} y={(h - pad.b) / 2} textAnchor="middle" transform={`rotate(-90 14 ${(h - pad.b) / 2})`} className="fill-[var(--muted)] text-[0.6875rem]">{metric.replace(/_/g, " ")}</text>
        {frontier.length > 1 && (
          <path d={frontier.map((p, i) => `${i ? "L" : "M"}${sx(p.latency_ms)},${sy(p.quality)}`).join(" ")} fill="none" stroke="var(--dense)" strokeOpacity={0.6} strokeDasharray="4 3" />
        )}
        {points.map((p) => (
          <g key={p.config_name} onMouseEnter={() => setHover(p.config_name)} onMouseLeave={() => setHover(null)}>
            {p.quality_low != null && p.quality_high != null && (
              <line x1={sx(p.latency_ms)} x2={sx(p.latency_ms)} y1={sy(p.quality_low)} y2={sy(p.quality_high)} stroke={p.on_frontier ? "var(--dense)" : "var(--line-strong)"} />
            )}
            <circle cx={sx(p.latency_ms)} cy={sy(p.quality)} r={hover === p.config_name ? 6 : 4.5} fill={p.on_frontier ? "var(--dense)" : "var(--surface)"} stroke={p.on_frontier ? "var(--dense)" : "var(--muted)"} />
            <title>{`${p.config_name}: ${p.quality.toFixed(3)} at ${formatMs(p.latency_ms)}`}</title>
          </g>
        ))}
        {labels
          .filter((l) => l.id !== activeLabel?.id)
          .map((l) => (
            <text key={l.id} x={l.x} y={l.y} textAnchor={l.anchor} className="pointer-events-none fill-[var(--fg)] font-mono text-[0.625rem]">{l.id}</text>
          ))}
        {activeLabel && (
          <g className="pointer-events-none">
            <rect x={activeLabel.box.x0 - 3} y={activeLabel.box.y0 - 2} width={activeLabel.box.x1 - activeLabel.box.x0 + 6} height={activeLabel.box.y1 - activeLabel.box.y0 + 4} fill="var(--surface)" stroke="var(--line-strong)" />
            <text x={activeLabel.x} y={activeLabel.y} textAnchor={activeLabel.anchor} className="fill-[var(--fg)] font-mono text-[0.625rem]">{activeLabel.id}</text>
          </g>
        )}
      </svg>
      <figcaption className="mt-1 text-xs text-muted">
        Filled points are on the Pareto frontier: no other configuration is both better and faster. Vertical bars are bootstrap 95% intervals.
      </figcaption>
    </figure>
  );
}

export function RiskCoverage({ curve, target, share, chosen }: { curve: CurvePoint[]; target: number; share: string; chosen?: number }) {
  const w = 520;
  const h = 260;
  const pad = { l: 44, r: 12, t: 12, b: 36 };
  const maxRisk = Math.max(target * 2, ...curve.map((c) => c.risk_upper ?? c.risk), 0.05);
  const sx = (c: number) => pad.l + c * (w - pad.l - pad.r);
  const sy = (r: number) => h - pad.b - (r / maxRisk) * (h - pad.t - pad.b);
  const sorted = [...curve].sort((a, b) => a.coverage - b.coverage);
  const pick = chosen != null ? curve.reduce((best, c) => (Math.abs(c.threshold - chosen) < Math.abs(best.threshold - chosen) ? c : best), curve[0]!) : undefined;
  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="w-full" role="img" aria-label="Risk against coverage as the abstention threshold moves">
      {[0, 0.25, 0.5, 0.75, 1].map((c) => (
        <text key={c} x={sx(c)} y={h - pad.b + 14} textAnchor="middle" className="fill-[var(--faint)] font-mono text-[0.625rem]">{Math.round(c * 100)}%</text>
      ))}
      {[0, maxRisk / 2, maxRisk].map((r) => (
        <g key={r}>
          <line x1={pad.l} x2={w - pad.r} y1={sy(r)} y2={sy(r)} stroke="var(--line)" />
          <text x={pad.l - 6} y={sy(r) + 3} textAnchor="end" className="fill-[var(--faint)] font-mono text-[0.625rem]">{(r * 100).toFixed(0)}%</text>
        </g>
      ))}
      <line x1={pad.l} x2={w - pad.r} y1={sy(target)} y2={sy(target)} stroke="var(--partial)" strokeDasharray="5 4" />
      <text x={w - pad.r} y={sy(target) - 5} textAnchor="end" className="fill-[var(--partial)] text-[0.625rem]">target risk {(target * 100).toFixed(0)}% {share}</text>
      {sorted.some((c) => c.risk_upper != null) && (
        <path d={sorted.map((c, i) => `${i ? "L" : "M"}${sx(c.coverage)},${sy(c.risk_upper ?? c.risk)}`).join(" ")} fill="none" stroke="var(--unsupported)" strokeOpacity={0.6} strokeDasharray="2 3" />
      )}
      <path d={sorted.map((c, i) => `${i ? "L" : "M"}${sx(c.coverage)},${sy(c.risk)}`).join(" ")} fill="none" stroke="var(--dense)" strokeWidth={1.8} />
      {pick && <circle cx={sx(pick.coverage)} cy={sy(pick.risk)} r={5} fill="var(--dense)" />}
      <text x={(w + pad.l) / 2} y={h - 4} textAnchor="middle" className="fill-[var(--muted)] text-[0.6875rem]">coverage (share of questions answered)</text>
    </svg>
  );
}

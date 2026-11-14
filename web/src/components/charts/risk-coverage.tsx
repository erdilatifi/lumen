import { useState, type PointerEvent } from "react";
import type { CurvePoint } from "@/api/types";
import { nearestCurvePoint, niceTicks } from "./scales";
import { ChartTip } from "./tip";

const W = 560;
const H = 280;
const PAD = { l: 46, r: 16, t: 14, b: 40 };

const pct = (v: number, d = 1) => `${(v * 100).toFixed(d)}%`;

export function RiskCoverage({ curve, target, chosen }: { curve: CurvePoint[]; target: number; chosen?: number }) {
  const [hover, setHover] = useState<CurvePoint | null>(null);
  const maxRisk = Math.max(target * 2, ...curve.map((c) => c.risk_upper ?? c.risk), 0.05);
  const sx = (c: number) => PAD.l + c * (W - PAD.l - PAD.r);
  const sy = (r: number) => H - PAD.b - (r / maxRisk) * (H - PAD.t - PAD.b);
  const sorted = [...curve].sort((a, b) => a.coverage - b.coverage);
  const pick = chosen != null && curve.length ? nearestCurvePoint(curve, chosen) : undefined;
  const line = (f: (c: CurvePoint) => number) => sorted.map((c, i) => `${i ? "L" : "M"}${sx(c.coverage)},${sy(f(c))}`).join(" ");
  const hasUpper = sorted.some((c) => c.risk_upper != null);
  const band = hasUpper ? `${line((c) => c.risk_upper ?? c.risk)} ${[...sorted].reverse().map((c) => `L${sx(c.coverage)},${sy(c.risk)}`).join(" ")} Z` : "";
  const yticks = niceTicks(0, maxRisk, 4);

  const onMove = (e: PointerEvent<SVGRectElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const cov = (e.clientX - rect.left) / rect.width;
    setHover(sorted.reduce((best, c) => (Math.abs(c.coverage - cov) < Math.abs(best.coverage - cov) ? c : best), sorted[0]!));
  };
  const shown = hover ?? pick;

  return (
    <figure className="overflow-x-auto overscroll-x-contain sm:overflow-visible">
      <div className="relative min-w-[440px] sm:min-w-0">
        <svg viewBox={`0 0 ${W} ${H}`} className="w-full overflow-visible" role="img" aria-label="Risk against coverage as the abstention threshold moves">
          {[0, 0.25, 0.5, 0.75, 1].map((c) => (
            <text key={c} x={sx(c)} y={H - PAD.b + 15} textAnchor="middle" className="fill-[var(--faint)] font-mono text-[10px]">{Math.round(c * 100)}%</text>
          ))}
          {yticks.map((r) => (
            <g key={r}>
              <line x1={PAD.l} x2={W - PAD.r} y1={sy(r)} y2={sy(r)} stroke="var(--line)" />
              <text x={PAD.l - 6} y={sy(r) + 3} textAnchor="end" className="fill-[var(--faint)] font-mono text-[10px]">{pct(r, 0)}</text>
            </g>
          ))}
          <text x={(W + PAD.l) / 2} y={H - 5} textAnchor="middle" className="fill-[var(--muted)] text-[11px]">coverage: share of questions answered</text>
          <text x={12} y={(H - PAD.b) / 2} textAnchor="middle" transform={`rotate(-90 12 ${(H - PAD.b) / 2})`} className="fill-[var(--muted)] text-[11px]">risk: wrong among answered</text>
          {hasUpper && <path d={band} fill="var(--unsupported)" fillOpacity={0.1} className="viz-move" />}
          <line x1={PAD.l} x2={W - PAD.r} y1={sy(target)} y2={sy(target)} stroke="var(--partial)" strokeWidth={1.5} />
          <text x={W - PAD.r} y={sy(target) - 5} textAnchor="end" className="fill-[var(--muted)] text-[10px]">target risk {pct(target, 0)}</text>
          {hasUpper && <path d={line((c) => c.risk_upper ?? c.risk)} pathLength={1} fill="none" stroke="var(--unsupported)" strokeOpacity={0.75} strokeWidth={1.5} className="viz-draw" />}
          <path d={line((c) => c.risk)} pathLength={1} fill="none" stroke="var(--dense)" strokeWidth={2} strokeLinejoin="round" className="viz-draw viz-glow text-dense" />
          {shown && (
            <g className="pointer-events-none">
              <line className="viz-move" x1={sx(shown.coverage)} x2={sx(shown.coverage)} y1={PAD.t} y2={H - PAD.b} stroke="var(--line-strong)" />
              <circle className="viz-move" cx={sx(shown.coverage)} cy={sy(shown.risk)} r={5} fill="var(--dense)" stroke="var(--bg)" strokeWidth={2} />
              {shown.risk_upper != null && <circle className="viz-move" cx={sx(shown.coverage)} cy={sy(shown.risk_upper)} r={4} fill="var(--unsupported)" stroke="var(--bg)" strokeWidth={2} />}
            </g>
          )}
          <rect x={PAD.l} y={PAD.t} width={W - PAD.l - PAD.r} height={H - PAD.t - PAD.b} fill="transparent" onPointerMove={onMove} onPointerLeave={() => setHover(null)} />
        </svg>
        {shown && (
          <ChartTip
            x={sx(shown.coverage)}
            y={sy(shown.risk)}
            width={W}
            height={H}
            title={hover ? `threshold ${shown.threshold.toFixed(3)}` : `chosen threshold ${shown.threshold.toFixed(3)}`}
            rows={[
              { key: "c", value: pct(shown.coverage), label: "answered" },
              { key: "r", value: pct(shown.risk), label: "risk", color: "var(--dense)" },
              ...(shown.risk_upper != null ? [{ key: "u", value: pct(shown.risk_upper), label: "upper bound", color: "var(--unsupported)" }] : []),
            ]}
          />
        )}
      </div>
      <figcaption className="sticky left-0 mt-1 flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted">
        <span className="flex items-center gap-1.5"><span aria-hidden className="h-0.5 w-3 rounded-full bg-dense" />observed risk</span>
        {hasUpper && <span className="flex items-center gap-1.5"><span aria-hidden className="h-0.5 w-3 rounded-full bg-unsupported" />conformal upper bound</span>}
        <span className="flex items-center gap-1.5"><span aria-hidden className="h-0.5 w-3 rounded-full bg-partial" />target risk</span>
        <span>Move along the curve to read any threshold.</span>
      </figcaption>
    </figure>
  );
}

import { cn, formatMs } from "@/lib/utils";
import type { StageBar } from "./scales";
import { ChartTip } from "./tip";

const C = 60;
const INNER = 16;
const STEP = 5.2;
const MIN_DEG = 1.6;

function xy(r: number, deg: number): [number, number] {
  const a = ((deg - 90) * Math.PI) / 180;
  return [C + r * Math.cos(a), C + r * Math.sin(a)];
}

const point = (r: number, deg: number) => xy(r, deg).map((v) => v.toFixed(2)).join(",");

function dialArc(r: number, from: number, to: number) {
  const span = Math.max(MIN_DEG, Math.min(359.9, to - from));
  return `M${point(r, from)} A${r},${r} 0 ${span > 180 ? 1 : 0} 1 ${point(r, from + span)}`;
}

export function StageDial({
  items,
  total,
  active,
  onActive,
  className,
}: {
  items: StageBar[];
  total: number;
  active: number | null;
  onActive: (i: number | null) => void;
  className?: string;
}) {
  const outer = INNER + STEP * items.length;
  const ticks = Array.from({ length: 24 }, (_, i) => i * 15);
  const shown = active !== null ? items[active] : undefined;
  const angle = (ms: number) => (ms / total) * 360;
  const tip = shown && active !== null ? xy(INNER + STEP * (active + 0.5), angle(shown.start + shown.ms / 2)) : null;
  return (
    <div className={cn("relative shrink-0", className)}>
      <svg viewBox="0 0 120 120" className="size-full overflow-visible" role="img" aria-label={`Stage dial: angle is time from the start of the request, ${formatMs(total)} in total; each ring is one stage`}>
        {ticks.map((d) => {
          const [x1, y1] = xy(outer + 2, d);
          const [x2, y2] = xy(outer + (d % 90 ? 4 : 7), d);
          return <line key={d} x1={x1} y1={y1} x2={x2} y2={y2} stroke="var(--line-strong)" strokeWidth={0.6} />;
        })}
        {items.map((b, i) => {
          const r = INNER + STEP * (i + 0.5);
          const d = dialArc(r, angle(b.start), angle(b.start + b.ms));
          const dim = active !== null && active !== i;
          return (
            <g
              key={b.label}
              tabIndex={0}
              role="button"
              aria-label={`${b.label}: ${formatMs(b.ms)}, starting at ${formatMs(b.start)}`}
              className="viz-move outline-none"
              opacity={dim ? 0.25 : 1}
              onMouseEnter={() => onActive(i)}
              onMouseLeave={() => onActive(null)}
              onFocus={() => onActive(i)}
              onBlur={() => onActive(null)}
            >
              <circle cx={C} cy={C} r={r} fill="none" stroke="var(--line)" strokeWidth={0.5} />
              <path d={d} fill="none" stroke="transparent" strokeWidth={STEP} />
              <path
                d={d}
                pathLength={1}
                fill="none"
                stroke={b.color}
                strokeWidth={3.4}
                strokeLinecap="round"
                strokeDasharray={b.dashed ? "0.02 0.015" : undefined}
                className={b.dashed ? undefined : "viz-draw"}
                style={{ filter: `drop-shadow(0 0 2px ${b.color})`, animationDelay: `${i * 60}ms` }}
              />
            </g>
          );
        })}
        <text x={C} y={C - 1} textAnchor="middle" className="pointer-events-none fill-[var(--fg)] font-mono text-[9px]">
          {formatMs(total)}
        </text>
        <text x={C} y={C + 8} textAnchor="middle" className="pointer-events-none fill-[var(--faint)] font-mono text-[5px] uppercase tracking-[0.2em]">
          total
        </text>
      </svg>
      {shown && tip && (
        <ChartTip
          x={tip[0]}
          y={tip[1]}
          width={120}
          height={120}
          title={shown.label}
          rows={[
            { key: "ms", value: formatMs(shown.ms), label: "duration", color: shown.color },
            { key: "at", value: formatMs(shown.start), label: "starts at" },
            ...(shown.budget != null ? [{ key: "b", value: formatMs(shown.budget), label: "budget (p95)" }] : []),
          ]}
        />
      )}
    </div>
  );
}

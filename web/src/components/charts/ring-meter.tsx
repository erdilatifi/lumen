const SWEEP = 270;
const START = 135;

function polar(r: number, deg: number): [number, number] {
  const a = (deg * Math.PI) / 180;
  return [50 + r * Math.cos(a), 50 + r * Math.sin(a)];
}

function arcPath(r: number, from: number, to: number) {
  const [x0, y0] = polar(r, from);
  const [x1, y1] = polar(r, to);
  const large = to - from > 180 ? 1 : 0;
  return `M${x0.toFixed(2)},${y0.toFixed(2)} A${r},${r} 0 ${large} 1 ${x1.toFixed(2)},${y1.toFixed(2)}`;
}

export function RingMeter({
  label,
  value,
  tone,
  mark,
  markLabel,
  max = 1,
  lowerIsBetter = false,
  size = 84,
}: {
  label: string;
  value: number | null | undefined;
  tone: string;
  mark?: number | null;
  markLabel?: string;
  max?: number;
  lowerIsBetter?: boolean;
  size?: number;
}) {
  const v = Math.max(0, Math.min(1, value ?? 0));
  const known = value != null && !Number.isNaN(value);
  const fill = Math.min(1, v / max);
  const end = START + SWEEP * Math.max(fill, 0.0001);
  const markAt = mark != null ? START + SWEEP * Math.min(1, mark / max) : null;
  const ticks = Array.from({ length: 11 }, (_, i) => START + (SWEEP * i) / 10);
  const side = known && mark != null && v !== mark ? (v < mark ? "below" : "above") : null;
  const warn = side === (lowerIsBetter ? "above" : "below");
  return (
    <figure className="flex items-center gap-2" aria-label={`${label} ${known ? `${(v * 100).toFixed(0)}%` : "unknown"}${mark != null ? `, ${markLabel ?? "mark"} ${(mark * 100).toFixed(0)}%` : ""}`}>
      <svg viewBox="0 0 100 100" width={size} height={size} className="shrink-0 overflow-visible" aria-hidden>
        <path d={arcPath(40, START, START + SWEEP)} fill="none" stroke="var(--raised)" strokeWidth={6} strokeLinecap="round" />
        {ticks.map((t) => {
          const [x0, y0] = polar(46, t);
          const [x1, y1] = polar(49, t);
          return <line key={t} x1={x0} y1={y0} x2={x1} y2={y1} stroke="var(--line-strong)" strokeWidth={1} />;
        })}
        {known && (
          <path
            key={v}
            d={arcPath(40, START, end)}
            pathLength={1}
            fill="none"
            stroke={tone}
            strokeWidth={6}
            strokeLinecap="round"
            className="viz-draw"
            style={{ filter: `drop-shadow(0 0 4px ${tone})` }}
          />
        )}
        {markAt != null && <line x1={polar(32, markAt)[0]} y1={polar(32, markAt)[1]} x2={polar(50, markAt)[0]} y2={polar(50, markAt)[1]} stroke="var(--fg)" strokeWidth={1.5} />}
        <text x={50} y={53} textAnchor="middle" className="fill-[var(--fg)] font-mono text-[17px]">{known ? (v < 0.1 ? (v * 100).toFixed(1) : Math.round(v * 100)) : "–"}</text>
        <text x={50} y={66} textAnchor="middle" className="fill-[var(--faint)] font-mono text-[8px]">%</text>
      </svg>
      <figcaption className="min-w-0 text-xs">
        <div className="text-muted">{label}</div>
        {max < 1 && <div className="text-faint">scale 0–{(max * 100).toFixed(0)}%</div>}
        {mark != null && (
          <div className={warn ? "text-partial" : "text-faint"}>
            {markLabel ?? "mark"} {(mark * 100).toFixed(0)}%{side ? ` · ${side}` : ""}
          </div>
        )}
      </figcaption>
    </figure>
  );
}

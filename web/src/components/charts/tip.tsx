import type { ReactNode } from "react";

export interface TipRow {
  key: string;
  value: ReactNode;
  label: ReactNode;
  color?: string;
}

export function ChartTip({ x, y, width, height, title, rows }: { x: number; y: number; width: number; height: number; title?: ReactNode; rows: TipRow[] }) {
  const right = x / width > 0.62;
  const below = y / height < 0.25;
  return (
    <div
      role="status"
      className="pointer-events-none absolute z-10 min-w-36 rounded-sm border border-line-strong bg-bg/90 px-2.5 py-1.5 text-xs shadow-lg backdrop-blur"
      style={{
        left: `${(x / width) * 100}%`,
        top: `${(y / height) * 100}%`,
        transform: `translate(${right ? "calc(-100% - 12px)" : "12px"}, ${below ? "8px" : "calc(-100% - 8px)"})`,
      }}
    >
      {title && <div className="mb-1 truncate font-mono text-[10px] text-faint">{title}</div>}
      {rows.map((r) => (
        <div key={r.key} className="flex items-center gap-2">
          {r.color && <span aria-hidden className="h-0.5 w-3 rounded-full" style={{ background: r.color }} />}
          <span className="tabular font-mono font-medium text-fg">{r.value}</span>
          <span className="text-muted">{r.label}</span>
        </div>
      ))}
    </div>
  );
}

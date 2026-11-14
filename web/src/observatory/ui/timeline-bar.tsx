import { Pause, Play, RotateCcw } from "lucide-react";
import { useEffect, useRef, useState, type RefObject } from "react";
import type { Verdict } from "@/api/types";
import { Button } from "@/components/ui/button";
import { cn, formatMs } from "@/lib/utils";
import type { Clock } from "../engine/driver";
import { PARALLEL } from "../engine/instrument";
import { phaseHint, PHASES, type PhaseKey, type Timeline } from "../engine/timeline";

const TONE: Record<PhaseKey, string> = {
  probe: "var(--dense)",
  dense: "var(--dense)",
  keyword: "var(--keyword)",
  fusion: "var(--fused)",
  rerank: "var(--fused)",
  pack: "var(--fused)",
  generate: "var(--faint)",
  verify: "var(--supported)",
};

const VERDICT: Record<Verdict, string> = { supported: "var(--supported)", partial: "var(--partial)", unsupported: "var(--unsupported)" };

const CHAR_PX = 6.6;

const labelFits = (label: string, fraction: number, width: number) => fraction * width >= label.length * CHAR_PX + 8;

function useWidth() {
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const observer = new ResizeObserver(([entry]) => setWidth(entry?.contentRect.width ?? 0));
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  return [ref, width] as const;
}

export function TimelineBar({ timeline, clockRef, playhead, className }: { timeline: Timeline; clockRef: RefObject<Clock>; playhead: { clock: number; playing: boolean; phase: string | null }; className?: string }) {
  const total = Math.max(timeline.total, 0.001);
  const x = (t: number) => `${Math.min(100, (t / total) * 100)}%`;
  const seek = (t: number) => (clockRef.current = { clock: t, playing: false });
  const playing = playhead.playing && playhead.clock < total;
  const toggle = () => {
    const c = clockRef.current;
    clockRef.current = c.playing && c.clock < total ? { ...c, playing: false } : { clock: c.clock >= total ? 0 : c.clock, playing: true };
  };
  const [track, width] = useWidth();
  const lanes = [PHASES.filter((p) => !PARALLEL.has(p.key)), PHASES.filter((p) => PARALLEL.has(p.key))];
  return (
    <div className={cn("space-y-1.5", className)}>
      <div className="flex items-center gap-2">
        <Button size="sm" variant="ghost" aria-label={playing ? "Pause replay" : "Play replay"} onClick={toggle}>
          {playing ? <Pause /> : <Play />}
        </Button>
        <Button size="sm" variant="ghost" aria-label="Restart replay" onClick={() => (clockRef.current = { clock: 0, playing: true })}>
          <RotateCcw />
        </Button>
        <span className="label-mono min-w-0 flex-1 truncate normal-case tracking-normal text-muted">{phaseHint(playhead.phase)}</span>
        <span className="tabular font-mono text-[10px] text-faint">{playhead.clock.toFixed(1)} / {total.toFixed(1)} s</span>
      </div>
      <div
        ref={track}
        className="relative cursor-pointer select-none"
        role="slider"
        tabIndex={0}
        aria-label="Replay position"
        aria-valuemin={0}
        aria-valuemax={Number(total.toFixed(2))}
        aria-valuenow={Number(Math.min(playhead.clock, total).toFixed(2))}
        onKeyDown={(e) => {
          if (e.key === "ArrowRight") seek(Math.min(total, clockRef.current.clock + total / 40));
          if (e.key === "ArrowLeft") seek(Math.max(0, clockRef.current.clock - total / 40));
        }}
        onPointerDown={(e) => {
          const rect = e.currentTarget.getBoundingClientRect();
          seek(((e.clientX - rect.left) / rect.width) * total);
        }}
      >
        {lanes.map((lane, row) => (
          <div key={row} className="relative h-5">
            <div className="absolute inset-x-0 top-1/2 h-px bg-line" />
            {lane.map((p) => {
              const s = timeline.phases[p.key];
              if (!s) return null;
              const lit = playhead.clock >= s.start;
              return (
                <div key={p.key} className="absolute inset-y-0" style={{ left: x(s.start), width: `calc(${x(s.end)} - ${x(s.start)})` }} title={`${p.label}: ${formatMs(s.ms)}`}>
                  <div className="absolute inset-x-0 top-1/2 h-1 -translate-y-1/2 rounded-full transition-opacity" style={{ background: TONE[p.key], opacity: lit ? 0.9 : 0.25, boxShadow: lit ? `0 0 8px ${TONE[p.key]}` : undefined }} />
                  {labelFits(p.label, (s.end - s.start) / total, width) && (
                    <span className="absolute -top-0.5 left-0 whitespace-nowrap font-mono text-[9px] uppercase tracking-[0.1em] text-faint">{p.label}</span>
                  )}
                </div>
              );
            })}
            {row === 1 &&
              timeline.claims.map((c, i) => (
                <span key={i} className="absolute top-1/2 size-1.5 -translate-x-1/2 -translate-y-1/2 rounded-full ring-2 ring-bg" style={{ left: x(c.at), background: VERDICT[c.verdict], opacity: playhead.clock >= c.at ? 1 : 0.3 }} title={`sentence ${i + 1}: ${c.verdict}`} />
              ))}
          </div>
        ))}
        {timeline.abstainAt !== null && <span className="absolute inset-y-0 w-px bg-partial" style={{ left: x(timeline.abstainAt) }} title="abstained" />}
        <span className="pointer-events-none absolute inset-y-0 w-px bg-fg shadow-[0_0_8px_var(--fg)]" style={{ left: x(playhead.clock) }} />
      </div>
      <dl className="hidden flex-wrap gap-x-3 gap-y-0.5 font-mono text-[10px] sm:flex">
        {PHASES.map((p) => {
          const s = timeline.phases[p.key];
          if (!s) return null;
          const lit = playhead.clock >= s.start;
          return (
            <div key={p.key} className="flex items-center gap-1">
              <span aria-hidden className="h-0.5 w-2.5 rounded-full" style={{ background: TONE[p.key] }} />
              <dt className={lit ? "text-muted" : "text-faint"}>{p.label}</dt>
              <dd className={cn("tabular", lit ? "text-fg" : "text-faint")}>{formatMs(s.ms)}</dd>
            </div>
          );
        })}
      </dl>
      <p className="hidden text-[10px] text-faint sm:block">Bar lengths follow the recorded stage latencies, with a short floor so fast stages stay visible. Dots on the lower lane are judged sentences.</p>
    </div>
  );
}

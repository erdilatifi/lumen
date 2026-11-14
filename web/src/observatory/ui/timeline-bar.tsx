import { Pause, Play, RotateCcw } from "lucide-react";
import type { RefObject } from "react";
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

const LANES = ["main", "parallel"];

const glow = (tone: string) => `0 0 4px color-mix(in oklab, ${tone} 40%, transparent)`;

export function TimelineBar({ timeline, clockRef, playhead, className }: { timeline: Timeline; clockRef: RefObject<Clock>; playhead: { clock: number; playing: boolean; phase: string | null }; className?: string }) {
  const total = Math.max(timeline.total, 0.001);
  const x = (t: number) => `${Math.min(100, (t / total) * 100)}%`;
  const seek = (t: number) => (clockRef.current = { clock: t, playing: false });
  const playing = playhead.playing && playhead.clock < total;
  const toggle = () => {
    const c = clockRef.current;
    clockRef.current = c.playing && c.clock < total ? { ...c, playing: false } : { clock: c.clock >= total ? 0 : c.clock, playing: true };
  };
  const shown = Math.min(playhead.clock, total);
  const lanes = [PHASES.filter((p) => !PARALLEL.has(p.key)), PHASES.filter((p) => PARALLEL.has(p.key))];
  return (
    <div className={cn("space-y-2", className)}>
      <div className="flex items-center gap-2">
        <Button size="sm" variant="ghost" aria-label={playing ? "Pause replay" : "Play replay"} onClick={toggle}>
          {playing ? <Pause /> : <Play />}
        </Button>
        <Button size="sm" variant="ghost" aria-label="Restart replay" onClick={() => (clockRef.current = { clock: 0, playing: true })}>
          <RotateCcw />
        </Button>
        <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-muted">{phaseHint(playhead.phase)}</span>
        <span className="tabular shrink-0 font-mono text-[10px] text-faint">{shown.toFixed(1)} / {total.toFixed(1)} s</span>
      </div>
      <div className="grid grid-cols-[auto_minmax(0,1fr)] items-stretch gap-x-3">
        <div aria-hidden className="grid gap-1.5">
          {LANES.map((l) => (
            <span key={l} className="flex h-4 items-center font-mono text-[9px] uppercase tracking-[0.1em] text-faint">{l}</span>
          ))}
        </div>
        <div
          className="relative grid cursor-pointer select-none gap-1.5"
          role="slider"
          tabIndex={0}
          aria-label="Replay position"
          aria-valuemin={0}
          aria-valuemax={Number(total.toFixed(2))}
          aria-valuenow={Number(shown.toFixed(2))}
          aria-valuetext={`${shown.toFixed(1)} of ${total.toFixed(1)} seconds`}
          onKeyDown={(e) => {
            if (e.key === "ArrowRight") seek(Math.min(total, clockRef.current.clock + total / 40));
            if (e.key === "ArrowLeft") seek(Math.max(0, clockRef.current.clock - total / 40));
            if (e.key === "Home") seek(0);
            if (e.key === "End") seek(total);
          }}
          onPointerDown={(e) => {
            const rect = e.currentTarget.getBoundingClientRect();
            seek(Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width)) * total);
          }}
        >
          {lanes.map((lane, row) => (
            <div key={row} className="relative h-4">
              <div className="absolute inset-x-0 top-1/2 h-px bg-line" />
              {lane.map((p) => {
                const s = timeline.phases[p.key];
                if (!s) return null;
                const lit = playhead.clock >= s.start;
                return (
                  <div
                    key={p.key}
                    className="absolute top-1/2 h-1 -translate-y-1/2 rounded-full transition-opacity"
                    style={{ left: x(s.start), width: `calc(${x(s.end)} - ${x(s.start)})`, background: TONE[p.key], opacity: lit ? 0.75 : 0.2, boxShadow: lit ? glow(TONE[p.key]) : undefined }}
                    title={`${p.label}: ${formatMs(s.ms)}`}
                  />
                );
              })}
              {row === 1 &&
                timeline.claims.map((c, i) => (
                  <span key={i} className="absolute top-1/2 size-2 -translate-x-1/2 -translate-y-1/2 rounded-full ring-2 ring-bg" style={{ left: x(c.at), background: VERDICT[c.verdict], opacity: playhead.clock >= c.at ? 1 : 0.35 }} title={`sentence ${i + 1}: ${c.verdict}`} />
                ))}
            </div>
          ))}
          {timeline.abstainAt !== null && <span className="absolute inset-y-0 w-px bg-partial" style={{ left: x(timeline.abstainAt) }} title="abstained" />}
          <span className="pointer-events-none absolute -inset-y-0.5 w-px bg-fg/70" style={{ left: x(shown) }} />
        </div>
      </div>
      <dl className="flex flex-wrap gap-x-3 gap-y-1 font-mono text-[10px]">
        {PHASES.map((p) => {
          const s = timeline.phases[p.key];
          if (!s) return null;
          const lit = playhead.clock >= s.start;
          return (
            <div key={p.key} className="flex items-center gap-1.5">
              <span aria-hidden className="h-1 w-2.5 rounded-full" style={{ background: TONE[p.key], opacity: lit ? 0.75 : 0.3 }} />
              <dt className={lit ? "text-muted" : "text-faint"}>{p.label}</dt>
              <dd className={cn("tabular", lit ? "text-fg" : "text-faint")}>{formatMs(s.ms)}</dd>
            </div>
          );
        })}
      </dl>
      <p className="hidden text-[10px] leading-4 text-faint xl:block">Bar lengths follow the recorded stage latencies, with a short floor so fast stages stay visible. The main lane is the critical path; BM25 and verification run alongside it on the parallel lane, where dots mark judged sentences.</p>
    </div>
  );
}

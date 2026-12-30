import { RotateCcw, SlidersHorizontal } from "lucide-react";
import { useState, type ReactNode } from "react";
import { Slider } from "@/components/ui/slider";
import { cn } from "@/lib/utils";
import type { Profile } from "./corpus";
import type { ColorBy } from "./detail";
import type { LayoutKind } from "./layouts";
import { COLOR_BY, LABEL_DENSITIES, LAYOUTS, detailBudget, type Prefs } from "./prefs";
import { CONTROLS_TEXT } from "@/text/controls";

const LAYOUT_LABEL: Record<LayoutKind, string> = { clusters: "clusters", order: "reading order", source: "by source", relevance: "relevance" };
const COLOR_LABEL: Record<ColorBy, string> = { cluster: "cluster", document: "document", source: "source", order: "position", relevance: "relevance" };

function Row({ label, value, children }: { label: string; value?: ReactNode; children: ReactNode }) {
  return (
    <div className="grid gap-1.5">
      <div className="flex items-baseline justify-between gap-2">
        <span className="label-mono">{label}</span>
        {value !== undefined && <span className="tabular font-mono text-[0.625rem] text-muted">{value}</span>}
      </div>
      {children}
    </div>
  );
}

function Segments<T extends string>({ label, options, value, names, disabled, onChange, columns }: { label: string; options: T[]; value: T; names?: Record<T, string>; disabled?: (o: T) => boolean; onChange: (v: T) => void; columns: number }) {
  return (
    <div className="grid gap-px border border-line bg-line" style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }} role="group" aria-label={label}>
      {options.map((o, i) => (
        <button
          key={o}
          type="button"
          style={i === options.length - 1 ? { gridColumn: `span ${columns - (i % columns)}` } : undefined}
          aria-pressed={value === o}
          disabled={disabled?.(o)}
          onClick={() => onChange(o)}
          className={cn(
            "truncate px-1.5 py-1.5 font-mono text-[0.625rem] uppercase tracking-[0.12em] transition-colors disabled:cursor-not-allowed disabled:opacity-35",
            value === o ? "bg-fg text-bg" : "bg-bg text-muted hover:text-fg",
          )}
        >
          {names?.[o] ?? o}
        </button>
      ))}
    </div>
  );
}

interface PanelProps {
  prefs: Prefs;
  profile: Profile;
  count: number;
  question: string | null;
  onChange: (patch: Partial<Prefs>) => void;
  onReset: () => void;
}

export function TuneToggle({ open, onToggle }: { open: boolean; onToggle: () => void }) {
  return (
    <button
      type="button"
      onClick={onToggle}
      aria-expanded={open}
      aria-controls="observatory-tune"
      className={cn("flex items-center gap-1.5 border border-line px-2 py-1.5 font-mono text-[0.625rem] uppercase tracking-[0.14em] backdrop-blur [&_svg]:size-3.5", open ? "bg-fg text-bg" : "bg-bg/70 text-muted hover:text-fg")}
    >
      <SlidersHorizontal />
      <span className="max-sm:sr-only">{CONTROLS_TEXT.tune}</span>
    </button>
  );
}

export function TunePanel({ prefs, profile, count, question, onChange, onReset }: PanelProps) {
  const [draft, setDraft] = useState<{ detail?: number; spacing?: number }>({});
  const detail = draft.detail ?? prefs.detail;
  const spacing = draft.spacing ?? prefs.spacing;
  const marks = detailBudget(detail, count);
  const commit = (patch: Partial<Prefs>) => {
    setDraft({});
    onChange(patch);
  };
  return (
    <div id="observatory-tune" className="brackets absolute right-4 top-14 z-20 grid max-h-[calc(100%-5rem)] w-60 gap-4 overflow-y-auto border border-line-strong bg-bg/90 p-3 backdrop-blur" role="region" aria-label={CONTROLS_TEXT.layoutControls}>
      <div className="grid gap-0.5">
        <span className="label-mono text-fg">{CONTROLS_TEXT.shape(profile.shape)}</span>
        <span className="tabular font-mono text-[0.625rem] text-faint">
          {profile.documents.toLocaleString()} {profile.documents === 1 ? CONTROLS_TEXT.doc : CONTROLS_TEXT.docs} · {CONTROLS_TEXT.chunks(count.toLocaleString())} · {profile.sources} {profile.sources === 1 ? CONTROLS_TEXT.source : CONTROLS_TEXT.sources}
        </span>
      </div>

      <Row label={CONTROLS_TEXT.layout}>
        <Segments label={CONTROLS_TEXT.layout2} options={LAYOUTS} value={prefs.layout} names={LAYOUT_LABEL} columns={2} disabled={(o) => o === "relevance" && !question} onChange={(layout) => onChange({ layout })} />
        {prefs.layout === "relevance" && question && <p className="line-clamp-2 text-[0.6875rem] leading-4 text-muted">{CONTROLS_TEXT.answerPathOf(question)}</p>}
        {!question && <p className="text-[0.625rem] leading-4 text-faint">{CONTROLS_TEXT.askAQuestionTo}</p>}
      </Row>

      <Row label={CONTROLS_TEXT.colour}>
        <Segments label={CONTROLS_TEXT.colourBy} options={COLOR_BY} value={prefs.colorBy} names={COLOR_LABEL} columns={3} disabled={(o) => o === "relevance" && !question} onChange={(colorBy) => onChange({ colorBy })} />
      </Row>

      <Row label={CONTROLS_TEXT.detail} value={`${detail === null ? "auto · " : ""}${marks.toLocaleString()} marks`}>
        <div className="flex items-center gap-2">
          <Slider
            value={[detail ?? marks / Math.max(1, count)]}
            min={0.02}
            max={1}
            step={0.01}
            aria-label={CONTROLS_TEXT.pointDetail}
            onValueChange={([v]) => setDraft((d) => ({ ...d, detail: v ?? 1 }))}
            onValueCommit={([v]) => commit({ detail: v ?? 1 })}
          />
          <button
            type="button"
            aria-pressed={prefs.detail === null}
            onClick={() => commit({ detail: null })}
            className={cn("shrink-0 border border-line px-1.5 py-0.5 font-mono text-[0.5625rem] uppercase tracking-[0.12em]", prefs.detail === null ? "bg-fg text-bg" : "text-muted hover:text-fg")}
          >
            {CONTROLS_TEXT.auto}
          </button>
        </div>
      </Row>

      <Row label={CONTROLS_TEXT.labels}>
        <Segments label={CONTROLS_TEXT.labelDensity} options={LABEL_DENSITIES} value={prefs.labels} columns={3} onChange={(labels) => onChange({ labels })} />
      </Row>

      <Row label={CONTROLS_TEXT.spacing} value={`${Math.round(spacing * 100)}%`}>
        <Slider
          value={[spacing]}
          min={0}
          max={1}
          step={0.01}
          aria-label={CONTROLS_TEXT.spacing2}
          onValueChange={([v]) => setDraft((d) => ({ ...d, spacing: v ?? 0 }))}
          onValueCommit={([v]) => commit({ spacing: v ?? 0 })}
        />
      </Row>

      <button type="button" onClick={onReset} className="label-mono flex items-center justify-center gap-1.5 border border-line py-1.5 hover:border-line-strong hover:text-fg">
        <RotateCcw className="size-3" /> {CONTROLS_TEXT.resetTo(profile.shape)}
      </button>
    </div>
  );
}

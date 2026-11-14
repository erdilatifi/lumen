import { Pause, Play } from "lucide-react";
import { useId } from "react";
import { cn } from "@/lib/utils";
import { COLOUR_BY, type ColourBy } from "../engine/colour";
import { useFieldSettings } from "../engine/settings";

export function FieldControls({ className, allow = COLOUR_BY.map((c) => c.key) }: { className?: string; allow?: ColourBy[] }) {
  const { colourBy, density, paused, setColourBy, setDensity, togglePaused } = useFieldSettings();
  const id = useId();
  const options = COLOUR_BY.filter((c) => allow.includes(c.key));
  return (
    <div className={cn("flex flex-wrap items-center gap-2 rounded-sm border border-line bg-bg/70 p-1 backdrop-blur", className)}>
      <div role="radiogroup" aria-label="Colour by" className="flex">
        {options.map((c) => (
          <button
            key={c.key}
            type="button"
            role="radio"
            aria-checked={colourBy === c.key}
            title={c.hint}
            onClick={() => setColourBy(c.key)}
            className={cn("rounded-sm px-2 py-1 font-mono text-[10px] uppercase tracking-[0.12em]", colourBy === c.key ? "bg-raised text-fg" : "text-faint hover:text-fg")}
          >
            {c.label}
          </button>
        ))}
      </div>
      <span aria-hidden className="hidden h-4 w-px bg-line sm:block" />
      <label htmlFor={id} className="hidden items-center sm:flex gap-2 px-1 font-mono text-[10px] uppercase tracking-[0.12em] text-faint">
        detail
        <input
          id={id}
          type="range"
          min={10}
          max={100}
          step={5}
          value={Math.round(density * 100)}
          onChange={(e) => setDensity(Number(e.target.value) / 100)}
          className="h-1 w-20 cursor-pointer accent-[var(--fg)]"
        />
        <span className="tabular w-8 text-right text-muted">{Math.round(density * 100)}%</span>
      </label>
      <span aria-hidden className="h-4 w-px bg-line" />
      <button
        type="button"
        onClick={togglePaused}
        aria-pressed={paused}
        className="flex items-center gap-1 rounded-sm px-2 py-1 font-mono text-[10px] uppercase tracking-[0.12em] text-faint hover:text-fg [&_svg]:size-3"
      >
        {paused ? <Play /> : <Pause />} {paused ? "resume" : "pause"}
      </button>
    </div>
  );
}

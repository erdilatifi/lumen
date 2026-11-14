import type { ReactNode } from "react";
import { cn } from "@/lib/utils";
import { COLOUR_BY, scoreRamp, type ColourBy } from "../engine/colour";
import type { Palette } from "../model";
import { rgbCss } from "../palette";

export function Swatch({ color, label, ring }: { color: string; label: ReactNode; ring?: boolean }) {
  return (
    <span className="flex items-center gap-1.5">
      <span className={cn("size-2.5 shrink-0 rounded-full", ring && "ring-1 ring-fg/60")} style={{ background: color }} />
      {label}
    </span>
  );
}

export function QueryLegend({ palette }: { palette: Palette }) {
  return (
    <>
      <Swatch color={rgbCss(palette.dense)} label="dense hit" />
      <Swatch color={rgbCss(palette.keyword)} label="BM25 hit" />
      <Swatch color={rgbCss(palette.fused)} label="in both lists" />
      <Swatch color={rgbCss(palette.supported)} label="cited, supported" />
      <Swatch color={rgbCss(palette.partial)} label="cited, partly supported" />
      <Swatch color={rgbCss(palette.unsupported)} label="cited, unsupported" />
    </>
  );
}

export function ColourLegend({ colourBy, palette, query }: { colourBy: ColourBy; palette: Palette; query: boolean }) {
  const hint = COLOUR_BY.find((c) => c.key === colourBy)?.hint;
  return (
    <div className="grid gap-1.5">
      {colourBy === "score" && (
        <div className="grid gap-1">
          <div className="h-1.5 rounded-full" style={{ background: `linear-gradient(90deg, ${[0, 0.3, 0.6, 0.8, 1].map((t) => rgbCss(scoreRamp(t, palette))).join(",")})` }} />
          <div className="flex justify-between font-mono text-[10px] text-faint">
            <span>0</span>
            <span>fused score ÷ top score</span>
            <span>1</span>
          </div>
          {!query && <span className="text-faint">Ask a question to score the chunks.</span>}
        </div>
      )}
      <span className="text-faint">{hint}</span>
    </div>
  );
}

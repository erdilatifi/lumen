import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { backend } from "@/api/backend-context";
import type { Hit, ProjectionMeta, TraceRecord } from "@/api/types";
import { RingMeter } from "@/components/charts/ring-meter";
import { stageBars, stageTotal } from "@/components/charts/scales";
import { StageDial } from "@/components/charts/stage-dial";
import { Badge } from "@/components/ui/badge";
import { ErrorNote, Skeleton } from "@/components/ui/misc";
import type { ProjectionBuffer } from "@/lib/projection";
import { provenance, type Palette } from "../model";
import { rgbCss } from "../palette";

export function HitRow({ hit, palette, onPick }: { hit: Hit; palette: Palette; onPick: () => void }) {
  const p = provenance(hit);
  const color = { both: palette.fused, dense: palette.dense, keyword: palette.keyword }[p];
  return (
    <li>
      <button type="button" onClick={onPick} className="flex w-full items-start gap-2 px-3 py-2 text-left hover:bg-raised/60">
        <span className="tabular w-5 shrink-0 pt-0.5 text-right font-mono text-[11px] text-faint">{hit.rank + 1}</span>
        <span className="mt-1.5 size-2 shrink-0 rounded-full" style={{ background: rgbCss(color) }} />
        <span className="min-w-0 flex-1">
          <span className="block truncate text-xs">{hit.document_title || hit.document_uri}</span>
          <span className="block truncate text-[11px] text-faint">{hit.chunk.heading_path.join(" › ") || hit.chunk.text.slice(0, 80)}</span>
        </span>
        <span className="flex shrink-0 flex-col items-end gap-0.5">
          <span className="font-mono text-[10px] text-faint">{p === "both" ? "dense+kw" : p}</span>
          {hit.in_context && <Badge tone="dense">packed</Badge>}
        </span>
      </button>
    </li>
  );
}

export function Inspector({ buffer, meta, index }: { buffer: ProjectionBuffer; meta: ProjectionMeta; index: number }) {
  const doc = meta.documents[buffer.documents[index] ?? -1];
  const start = buffer.starts[index] ?? 0;
  const end = buffer.ends[index] ?? 0;
  const cluster = meta.clusters.find((c) => c.id === buffer.clusters[index]);
  const passage = useQuery({
    queryKey: ["passage", doc?.id, start, end],
    queryFn: () => backend().passage(doc!.id, start, end, 0),
    enabled: !!doc && end > start,
  });
  return (
    <div className="space-y-3 p-4">
      <div>
        <div className="text-sm font-medium">{doc?.title || doc?.uri || "Unknown document"}</div>
        <div className="truncate font-mono text-[11px] text-faint">{doc?.uri} · chars {start.toLocaleString()}–{end.toLocaleString()}</div>
      </div>
      {cluster && (
        <div className="text-xs text-muted">
          Cluster <span className="text-fg">{cluster.label}</span> · {cluster.terms.slice(0, 5).join(", ")}
        </div>
      )}
      {passage.isLoading ? (
        <Skeleton className="h-32" />
      ) : passage.data ? (
        <pre className="max-h-[40vh] overflow-auto whitespace-pre-wrap rounded-md border border-line bg-bg p-3 font-mono text-[11px] leading-5 text-muted">{passage.data.text}</pre>
      ) : (
        <ErrorNote error={passage.error} />
      )}
    </div>
  );
}

export function TraceSummary({ trace, threshold }: { trace: TraceRecord; threshold?: number }) {
  const items = stageBars(trace.timings);
  const [active, setActive] = useState<number | null>(null);
  return (
    <div className="grid grid-cols-[auto_1fr] items-center gap-3">
      <StageDial items={items} total={stageTotal(trace.timings, items)} active={active} onActive={setActive} className="size-28" />
      <div className="grid gap-2">
        <RingMeter label="Confidence" value={trace.confidence} tone="var(--fg)" mark={threshold} markLabel="answers above" size={56} />
        <RingMeter label="Evidence coverage" value={trace.coverage} tone="var(--supported)" size={56} />
      </div>
    </div>
  );
}

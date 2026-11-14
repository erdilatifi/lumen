import { useNavigate } from "@tanstack/react-router";
import { ArrowUpRight, Crosshair, X } from "lucide-react";
import { useMemo, useRef, useState } from "react";
import { indexOfPk } from "@/lib/projection";
import type { AskState } from "@/lib/use-ask";
import { cn, formatScore } from "@/lib/utils";
import { baseStyle, documentThread } from "@/observatory/engine/colour";
import { useArrivals, useIngest, useLiveEngine, usePlayhead } from "@/observatory/engine/hooks";
import { useFieldSettings } from "@/observatory/engine/settings";
import { phaseHint } from "@/observatory/engine/timeline";
import { usePalette, useProjection } from "@/observatory/data";
import { locateHits, normalisePoint, queryAnchor, replayLinks } from "@/observatory/model";
import { webglAvailable } from "@/observatory/palette";
import { Plane } from "@/observatory/plane";
import { Scene } from "@/observatory/scene";
import { FieldControls } from "@/observatory/ui/field-controls";
import { Inspector } from "@/observatory/ui/panels";

const HOME: [number, number, number] = [0, 0.6, 4.1];

function statusOf(state: AskState, located: number, packed: number, phase: string | null) {
  if (state.status === "retrieving") return "retrieving";
  if (phase === "abstain") return "abstained";
  if (state.status === "streaming") return phase === "verify" || phase === "generate" ? "generating · verifying" : (phase ?? "retrieved");
  if (located) return `${located} hits · ${packed} packed`;
  return state.retrieval ? "hits outside this map" : "idle";
}

export function CorpusField({
  indexId,
  collectionId,
  state,
  activeTag,
  onPickTag,
}: {
  indexId: string | undefined;
  collectionId: string | undefined;
  state: AskState;
  activeTag: string | null;
  onPickTag: (tag: string | null) => void;
}) {
  const navigate = useNavigate();
  const [gl] = useState(webglAvailable);
  const { meta, buffer } = useProjection(indexId);
  const palette = usePalette(meta.data?.clusters.length ?? 1);
  const [hover, setHover] = useState<{ index: number; x: number; y: number } | null>(null);
  const [resetKey, setResetKey] = useState(0);
  const [quality, setQuality] = useState("");
  const labelLayer = useRef<HTMLDivElement>(null);
  const colourBy = useFieldSettings((s) => s.colourBy);
  const retrieval = state.retrieval;
  const traceId = state.done?.trace_id ?? retrieval?.trace_id;

  const pkIndex = useMemo(() => (buffer.data ? indexOfPk(buffer.data) : new Map<number, number>()), [buffer.data]);
  const located = useMemo(() => (retrieval && retrieval.index_id === indexId ? locateHits(retrieval.hits, pkIndex) : []), [retrieval, indexId, pkIndex]);
  const tagOfChunk = useMemo(() => {
    const map = new Map<string, string>();
    retrieval?.sources.forEach((s) => s.chunk_ids.forEach((id) => map.set(id, s.tag)));
    return map;
  }, [retrieval]);

  const selected = useMemo(() => {
    if (!activeTag) return null;
    return located.find((l) => tagOfChunk.get(l.hit.chunk.id) === activeTag)?.index ?? null;
  }, [activeTag, located, tagOfChunk]);

  const ingest = useIngest(collectionId, indexId);
  const fresh = useArrivals(buffer.data, indexId);
  const engine = useLiveEngine(state, buffer.data, located, ingest, fresh);
  const playhead = usePlayhead(engine.timeline, engine.clock);

  const thread = useMemo(() => (buffer.data && colourBy === "document" ? documentThread(buffer.data, selected ?? hover?.index ?? null) : []), [buffer.data, colourBy, selected, hover]);
  const rendered = useMemo(() => {
    const p = buffer.data;
    const m = meta.data;
    if (!p || !m || !palette) return null;
    const labels =
      located.length || colourBy !== "topic"
        ? []
        : [...m.clusters]
            .sort((a, b) => b.size - a.size)
            .slice(0, 5)
            .map((c) => ({ position: normalisePoint(c.centroid, m.bounds), text: c.label }));
    return { styling: baseStyle(p, palette, { colourBy, focus: null, located, thread }), labels };
  }, [buffer.data, meta.data, palette, located, colourBy, thread]);

  const reticle = useMemo(() => {
    const l = selected === null ? undefined : located.find((x) => x.index === selected);
    if (!l) return null;
    const lines = [
      `${tagOfChunk.get(l.hit.chunk.id) ?? ""} · rank ${l.hit.rank + 1}${l.hit.in_context ? " · packed" : ""}`,
      l.hit.dense_score != null ? `cosine ${formatScore(l.hit.dense_score)}` : "keyword match only",
    ];
    return { title: l.hit.document_title || l.hit.document_uri, lines };
  }, [selected, located, tagOfChunk]);

  const [peek, setPeek] = useState<{ index: number; buffer: unknown } | null>(null);
  const pick = (index: number | null) => {
    setPeek(null);
    if (index === null) return onPickTag(null);
    const hit = located.find((l) => l.index === index);
    const tag = hit && tagOfChunk.get(hit.hit.chunk.id);
    if (tag) onPickTag(tag);
    else setPeek({ index, buffer: buffer.data });
  };
  const peeking = peek && peek.buffer === buffer.data ? peek.index : null;

  if (!indexId) return null;

  const hoverDoc = hover && buffer.data && meta.data ? meta.data.documents[buffer.data.documents[hover.index] ?? -1] : undefined;
  const hoverHit = hover ? located.find((l) => l.index === hover.index) : undefined;
  const packed = located.filter((l) => l.hit.in_context).length;
  const status = statusOf(state, located.length, packed, playhead.phase);
  const busy = state.status === "retrieving" || state.status === "streaming";
  const onHover = (index: number | null, x: number, y: number) => setHover(index === null ? null : { index, x, y });

  return (
    <section aria-label="Corpus field" className="brackets relative h-80 overflow-hidden rounded-lg border border-line bg-bg/60 sm:h-[26rem]">
      <div aria-hidden className="vignette pointer-events-none absolute inset-0 z-[1]" />
      {busy && (
        <div aria-hidden className="pointer-events-none absolute inset-x-0 top-0 z-[2] h-px overflow-hidden">
          <div className="animate-scan h-full w-1/3 bg-gradient-to-r from-transparent via-fg to-transparent" />
        </div>
      )}
      {!rendered || !buffer.data || !palette ? (
        <div className="grid size-full place-items-center">
          <span className="label-mono animate-pulse-soft">Loading field {meta.data ? `· ${meta.data.count.toLocaleString()} points` : ""}</span>
        </div>
      ) : gl ? (
        <>
          <Scene
            positions={buffer.data.positions}
            styling={rendered.styling}
            engine={engine}
            palette={palette}
            selected={selected}
            hovered={hover?.index ?? null}
            labels={rendered.labels}
            labelLayer={labelLayer}
            autoRotate={!located.length && selected === null && !ingest.active}
            instrument
            neighbours={!located.length}
            signals={!located.length}
            reticle={reticle}
            onQuality={setQuality}
            home={HOME}
            resetKey={resetKey}
            onHover={onHover}
            onSelect={pick}
          />
          <div ref={labelLayer} className="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden>
            {rendered.labels.map((l) => (
              <span key={l.text} className="label-mono absolute left-0 top-0 whitespace-nowrap border-l border-fg/40 bg-bg/85 px-1.5 py-0.5 text-muted backdrop-blur-sm">
                {l.text}
              </span>
            ))}
          </div>
        </>
      ) : (
        <Plane
          positions={buffer.data.positions}
          styling={rendered.styling}
          links={replayLinks(located, 4, palette)}
          anchor={queryAnchor(buffer.data, located)}
          selected={selected}
          labels={rendered.labels}
          onHover={onHover}
          onSelect={pick}
        />
      )}

      <div className="pointer-events-none absolute inset-x-3 top-2.5 z-10 flex items-start justify-between gap-3">
        <span className="label-mono">
          field · {meta.data?.count.toLocaleString() ?? "–"} chunks · {meta.data?.method ?? ""}
          {quality && <span className="hidden md:inline"> · render {quality}</span>}
        </span>
        <span className={cn("label-mono flex items-center gap-1.5", (busy || located.length > 0) && "text-fg", playhead.phase === "abstain" && "text-partial")}>
          <span className={cn("size-1 rounded-full bg-current", busy && "animate-pulse-soft")} /> {ingest.active ? `ingesting · ${Math.round(ingest.progress * 100)}%` : status}
        </span>
      </div>
      {engine.timeline && <p className="pointer-events-none absolute inset-x-3 top-8 z-10 max-w-md text-[11px] leading-4 text-muted">{phaseHint(playhead.phase)}</p>}
      <div className="absolute inset-x-3 bottom-2.5 z-10 flex flex-wrap items-end justify-between gap-2">
        {gl && <FieldControls allow={located.length ? undefined : ["topic", "document"]} />}
        <span className="flex items-center gap-1">
          <button type="button" onClick={() => setResetKey((k) => k + 1)} className="label-mono flex items-center gap-1 rounded-sm px-1.5 py-1 hover:bg-raised hover:text-fg">
            <Crosshair className="size-3" /> recentre
          </button>
          <button
            type="button"
            onClick={() => navigate(traceId ? { to: "/observatory", search: { trace: traceId, mode: "replay" } } : { to: "/observatory", search: { mode: "explore" } })}
            className="label-mono flex items-center gap-1 rounded-sm px-1.5 py-1 hover:bg-raised hover:text-fg"
          >
            observatory <ArrowUpRight className="size-3" />
          </button>
        </span>
      </div>

      {peeking !== null && buffer.data && meta.data && (
        <div className="absolute right-3 top-8 z-20 max-h-[calc(100%-5rem)] w-80 max-w-[calc(100%-1.5rem)] overflow-y-auto rounded-md border border-line-strong bg-bg/90 backdrop-blur-md">
          <button type="button" aria-label="Close passage" onClick={() => setPeek(null)} className="absolute right-2 top-2 rounded-sm p-1 text-faint hover:text-fg">
            <X className="size-3.5" />
          </button>
          <Inspector buffer={buffer.data} meta={meta.data} index={peeking} />
        </div>
      )}

      {hover && (
        <div className="pointer-events-none absolute z-20 max-w-xs rounded-sm border border-line-strong bg-bg/90 px-2.5 py-1.5 text-xs backdrop-blur" style={{ left: hover.x + 14, top: hover.y + 14 }}>
          <div className="truncate">{hoverDoc?.title || hoverDoc?.uri}</div>
          {hoverHit && (
            <div className="label-mono mt-0.5">
              rank {hoverHit.hit.rank + 1}
              {hoverHit.hit.in_context ? ` · packed ${tagOfChunk.get(hoverHit.hit.chunk.id) ?? ""}` : ""}
            </div>
          )}
        </div>
      )}
    </section>
  );
}

import { useNavigate } from "@tanstack/react-router";
import { ArrowUpRight, Crosshair } from "lucide-react";
import { useMemo, useRef, useState } from "react";
import type { EventOf } from "@/api/types";
import { indexOfPk } from "@/lib/projection";
import { cn, formatScore } from "@/lib/utils";
import { usePalette, useProjection } from "@/observatory/data";
import { exploreStyle, locateHits, normalisePoint, queryAnchor, replayLinks, replayStyle } from "@/observatory/model";
import { webglAvailable } from "@/observatory/palette";
import { Plane } from "@/observatory/plane";
import { Scene } from "@/observatory/scene";

const PACKED = 4;
const CONTEXT_ALPHA = 0.2;
const HOME: [number, number, number] = [0, 0.3, 2.15];

export function CorpusField({
  indexId,
  retrieval,
  retrieving,
  activeTag,
  traceId,
  onPickTag,
}: {
  indexId: string | undefined;
  retrieval: EventOf<"retrieval"> | null;
  retrieving: boolean;
  activeTag: string | null;
  traceId: string | undefined;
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

  const pkIndex = useMemo(() => (buffer.data ? indexOfPk(buffer.data) : new Map<number, number>()), [buffer.data]);
  const located = useMemo(
    () => (retrieval && retrieval.index_id === indexId ? locateHits(retrieval.hits, pkIndex) : []),
    [retrieval, indexId, pkIndex],
  );
  const tagOfChunk = useMemo(() => {
    const map = new Map<string, string>();
    retrieval?.sources.forEach((s) => s.chunk_ids.forEach((id) => map.set(id, s.tag)));
    return map;
  }, [retrieval]);

  const rendered = useMemo(() => {
    const p = buffer.data;
    const m = meta.data;
    if (!p || !m || !palette) return null;
    if (located.length) {
      const styling = replayStyle(p, palette, located, PACKED);
      styling.alphas.forEach((a, i) => (styling.alphas[i] = Math.max(a, CONTEXT_ALPHA)));
      return { styling, links: replayLinks(located, PACKED, palette), anchor: queryAnchor(p, located), labels: [] };
    }
    const labels = [...m.clusters]
      .sort((a, b) => b.size - a.size)
      .slice(0, 5)
      .map((c) => ({ position: normalisePoint(c.centroid, m.bounds), text: c.label }));
    return { styling: exploreStyle(p, palette), links: [], anchor: null, labels };
  }, [buffer.data, meta.data, palette, located]);

  const selected = useMemo(() => {
    if (!activeTag) return null;
    const hit = located.find((l) => tagOfChunk.get(l.hit.chunk.id) === activeTag);
    return hit?.index ?? null;
  }, [activeTag, located, tagOfChunk]);

  const reticle = useMemo(() => {
    const l = selected === null ? undefined : located.find((x) => x.index === selected);
    if (!l) return null;
    const lines = [
      `${tagOfChunk.get(l.hit.chunk.id) ?? ""} · rank ${l.hit.rank + 1}${l.hit.in_context ? " · packed" : ""}`,
      l.hit.dense_score != null ? `cosine ${formatScore(l.hit.dense_score)}` : "keyword match only",
    ];
    return { title: l.hit.document_title || l.hit.document_uri, lines };
  }, [selected, located, tagOfChunk]);

  const pick = (index: number | null) => {
    if (index === null) return onPickTag(null);
    const hit = located.find((l) => l.index === index);
    const tag = hit && tagOfChunk.get(hit.hit.chunk.id);
    if (tag) onPickTag(tag);
  };

  const hoverDoc = hover && buffer.data && meta.data ? meta.data.documents[buffer.data.documents[hover.index] ?? -1] : undefined;
  const hoverHit = hover ? located.find((l) => l.index === hover.index) : undefined;
  const packed = located.filter((l) => l.hit.in_context).length;
  const status = retrieving
    ? "retrieving"
    : located.length
      ? `${located.length} hits · ${packed} packed`
      : retrieval
        ? "hits outside this map"
        : "idle";

  if (!indexId) return null;

  const shared = rendered && {
    styling: rendered.styling,
    links: rendered.links,
    anchor: rendered.anchor,
    selected,
    labels: rendered.labels,
    onHover: (index: number | null, x: number, y: number) => setHover(index === null ? null : { index, x, y }),
    onSelect: pick,
  };

  return (
    <section
      aria-label="Corpus field"
      className="brackets relative h-72 overflow-hidden rounded-lg border border-line bg-bg/60 sm:h-80"
    >
      <div aria-hidden className="vignette pointer-events-none absolute inset-0 z-[1]" />
      {retrieving && <div aria-hidden className="pointer-events-none absolute inset-x-0 top-0 z-[2] h-px overflow-hidden"><div className="animate-scan h-full w-1/3 bg-gradient-to-r from-transparent via-fg to-transparent" /></div>}
      {!shared || !buffer.data ? (
        <div className="grid size-full place-items-center">
          <span className="label-mono animate-pulse-soft">Loading field {meta.data ? `· ${meta.data.count.toLocaleString()} points` : ""}</span>
        </div>
      ) : gl ? (
        <>
          <Scene
            {...shared}
            positions={buffer.data.positions}
            hovered={hover?.index ?? null}
            dark={palette?.dark ?? true}
            labelLayer={labelLayer}
            autoRotate={!located.length && selected === null}
            frame
            neighbours={!located.length}
            signals={!located.length}
            reticle={reticle}
            onQuality={setQuality}
            home={HOME}
            resetKey={resetKey}
          />
          <div ref={labelLayer} className="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden>
            {shared.labels.map((l) => (
              <span key={l.text} className="label-mono absolute left-0 top-0 whitespace-nowrap text-muted">
                {l.text}
              </span>
            ))}
          </div>
        </>
      ) : (
        <Plane positions={buffer.data.positions} {...shared} />
      )}

      <div className="pointer-events-none absolute inset-x-3 top-2.5 z-10 flex items-start justify-between gap-3">
        <span className="label-mono">
          field · {meta.data?.count.toLocaleString() ?? "–"} chunks · {meta.data?.method ?? ""}
          {quality && <span className="hidden md:inline"> · render {quality}</span>}
        </span>
        <span className={cn("label-mono flex items-center gap-1.5", (retrieving || located.length > 0) && "text-fg")}>
          <span className={cn("size-1 rounded-full bg-current", retrieving && "animate-pulse-soft")} /> {status}
        </span>
      </div>
      <div className="absolute inset-x-3 bottom-2.5 z-10 flex items-end justify-between gap-3">
        <span className="label-mono pointer-events-none hidden sm:inline">
          {located.length ? "ring = query · lines = retrieved · click a lit point" : "drag · scroll · arrow keys"}
        </span>
        <span className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => setResetKey((k) => k + 1)}
            className="label-mono flex items-center gap-1 rounded-sm px-1.5 py-1 hover:bg-raised hover:text-fg"
          >
            <Crosshair className="size-3" /> recentre
          </button>
          <button
            type="button"
            onClick={() =>
              navigate(traceId ? { to: "/observatory", search: { trace: traceId, mode: "replay" } } : { to: "/observatory", search: { mode: "explore" } })
            }
            className="label-mono flex items-center gap-1 rounded-sm px-1.5 py-1 hover:bg-raised hover:text-fg"
          >
            observatory <ArrowUpRight className="size-3" />
          </button>
        </span>
      </div>

      {hover && (
        <div
          className="pointer-events-none absolute z-20 max-w-xs rounded-sm border border-line-strong bg-bg/90 px-2.5 py-1.5 text-xs backdrop-blur"
          style={{ left: hover.x + 14, top: hover.y + 14 }}
        >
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

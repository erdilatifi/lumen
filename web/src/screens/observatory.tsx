import { useQuery } from "@tanstack/react-query";
import { useNavigate, useSearch } from "@tanstack/react-router";
import { Box, Compass, Crosshair, FlaskConical, Grid2x2, Pause, Play, Route, Shuffle, Table2, Waypoints, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { backend } from "@/api/backend-context";
import { useCollection, useEvalCases, useExperiment, useExperiments, useIndexes, useTrace, useTraces } from "@/api/queries";
import type { Hit, ProjectionMeta } from "@/api/types";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Select } from "@/components/ui/input";
import { Empty, ErrorNote, Figure, Skeleton } from "@/components/ui/misc";
import { Slider } from "@/components/ui/slider";
import { listedChoice } from "@/lib/ask-form";
import { indexOfPk, type ProjectionBuffer } from "@/lib/projection";
import { cn, docsLabel, formatScore, percent, timeAgo } from "@/lib/utils";
import {
  STAGES,
  alignByRange,
  alignPositions,
  evalMap,
  evalStyle,
  exploreStyle,
  locateHits,
  normalisePoint,
  provenance,
  queryAnchor,
  reach,
  replayLinks,
  replayStyle,
  type Link,
  type Palette,
  type Styling,
} from "@/observatory/model";
import { TunePanel, TuneToggle } from "@/observatory/controls";
import { buildCorpus } from "@/observatory/corpus";
import { usePalette, useProjection } from "@/observatory/data";
import { applyDetail, detailWeights, tints } from "@/observatory/detail";
import { NO_FOCUS, isFocused, litFocus, pinPoint, pinRegion, type Focus } from "@/observatory/focus";
import { HoverTip } from "@/observatory/hover-tip";
import { LearnPanel } from "@/observatory/learn-panel";
import { ModeEmpty } from "@/observatory/mode-empty";
import { clusterCells, skylinePillars, type Pillar, type Vec3 } from "@/observatory/geometry";
import type { Tag } from "@/observatory/labels";
import { citedChunks, layoutCorpus, relevanceTiers } from "@/observatory/layouts";
import { rgbCss, webglAvailable, prefersReducedMotion } from "@/observatory/palette";
import { Plane } from "@/observatory/plane";
import { LABEL_COUNT, clearPrefs, defaultPrefs, detailBudget, loadPrefs, savePrefs, type Prefs } from "@/observatory/prefs";
import { Scene, type CellShell, type Core, type Scan } from "@/observatory/scene";
import type { ObservatorySearch } from "@/router";
import { useApp } from "@/state/app";

type Mode = NonNullable<ObservatorySearch["mode"]>;
type View = NonNullable<ObservatorySearch["view"]>;

const SKYLINE_HOME: [number, number, number] = [0, 0.55, 3.5];
const ORIGIN: Vec3 = [0, 0, 0];
const wideScreen = () => typeof window.matchMedia === "function" && window.matchMedia("(min-width: 768px)").matches;

const MODES: { key: Mode; label: string; icon: ReactNode; hint: string }[] = [
  { key: "explore", label: "Explore", icon: <Compass />, hint: "Every chunk placed by its embedding, coloured by topic cluster." },
  { key: "replay", label: "Query replay", icon: <Route />, hint: "Watch one recorded question move through dense, keyword, fusion and packing." },
  { key: "eval", label: "Eval overlay", icon: <FlaskConical />, hint: "Gold evidence of an eval run, coloured by whether retrieval found it." },
  { key: "morph", label: "Morph", icon: <Shuffle />, hint: "Interpolate between two layouts of the same chunks." },
];

const SWATCH_SHAPE = { disc: "rounded-full", square: "", diamond: "rotate-45 scale-[0.8]" };

function Swatch({ color, label, shape = "disc" }: { color: string; label: ReactNode; shape?: keyof typeof SWATCH_SHAPE }) {
  return (
    <span className="flex items-center gap-1.5">
      <span className={cn("size-2.5", SWATCH_SHAPE[shape])} style={{ background: color }} />
      {label}
    </span>
  );
}

interface Rendered {
  styling: Styling;
  links: Link[];
  anchor: [number, number, number] | null;
  labels: { position: [number, number, number]; text: string }[];
}

function clusterLabels(meta: ProjectionMeta, limit = 8) {
  return [...meta.clusters]
    .sort((a, b) => b.size - a.size)
    .slice(0, limit)
    .map((c) => ({ position: normalisePoint(c.centroid, meta.bounds), text: c.label }));
}

function HitRow({ hit, palette, onPick }: { hit: Hit; palette: Palette; onPick: () => void }) {
  const p = provenance(hit);
  const color = { both: palette.fused, dense: palette.dense, keyword: palette.keyword }[p];
  return (
    <li>
      <button type="button" onClick={onPick} className="flex w-full items-start gap-2 px-4 py-2 text-left transition-colors hover:bg-raised/60">
        <span className="tabular w-5 shrink-0 pt-0.5 text-right font-mono text-[0.6875rem] text-faint">{hit.rank + 1}</span>
        <span className={cn("mt-1.5 size-2 shrink-0", SWATCH_SHAPE[({ both: "diamond", dense: "disc", keyword: "square" } as const)[p]])} style={{ background: rgbCss(color) }} />
        <span className="min-w-0 flex-1">
          <span className="block truncate text-xs">{hit.document_title || hit.document_uri}</span>
          <span className="block truncate text-[0.6875rem] text-faint">{hit.chunk.heading_path.join(" › ") || hit.chunk.text.slice(0, 80)}</span>
        </span>
        <span className="flex shrink-0 flex-col items-end gap-0.5">
          <span className="font-mono text-[0.625rem] text-faint">{p === "both" ? "dense+kw" : p}</span>
          {hit.in_context && <Badge tone="dense">packed</Badge>}
        </span>
      </button>
    </li>
  );
}

function FocusCard({ buffer, meta, focus, onClear }: { buffer: ProjectionBuffer; meta: ProjectionMeta; focus: Focus; onClear: () => void }) {
  const doc = focus.point === null ? undefined : meta.documents[buffer.documents[focus.point] ?? -1];
  const regionId = focus.region ?? (focus.point === null ? null : (buffer.clusters[focus.point] ?? null));
  const region = meta.clusters.find((c) => c.id === regionId);
  return (
    <div className="brackets absolute left-4 top-14 z-10 w-64 max-w-[calc(100%-2rem)] border border-line-strong bg-bg/90 p-3 text-xs backdrop-blur" role="status">
      <div className="flex items-center justify-between gap-2">
        <span className="label-mono text-fg">{focus.point === null ? "pinned cluster" : `pinned chunk · #${focus.point}`}</span>
        <button type="button" onClick={onClear} aria-label="Clear focus" className="-m-1 p-1 text-muted hover:text-fg">
          <X className="size-3.5" />
        </button>
      </div>
      {doc && <div className="mt-2 line-clamp-2 font-medium leading-5">{doc.title || doc.uri}</div>}
      {region && <div className="mt-1 truncate text-muted">{region.label} · {region.size.toLocaleString()} chunks</div>}
      <div className="label-mono mt-2">esc or click empty space to clear</div>
    </div>
  );
}

function Inspector({ buffer, meta, index }: { buffer: ProjectionBuffer; meta: ProjectionMeta; index: number }) {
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
        <p className="label-mono mb-2">selected chunk · #{index}</p>
        <div className="text-sm font-medium">{doc?.title || doc?.uri || "Unknown document"}</div>
        <div className="truncate font-mono text-[0.6875rem] text-faint">{doc?.uri} · chars {start.toLocaleString()}–{end.toLocaleString()}</div>
      </div>
      {cluster && (
        <div className="text-xs text-muted">
          Cluster <span className="text-fg">{cluster.label}</span> · {cluster.terms.slice(0, 5).join(", ")}
        </div>
      )}
      {passage.isLoading ? (
        <Skeleton className="h-32" />
      ) : passage.data ? (
        <pre className="brackets max-h-[40vh] overflow-auto whitespace-pre-wrap border border-line bg-bg/70 p-3 font-mono text-[0.6875rem] leading-5 text-muted">{passage.data.text}</pre>
      ) : (
        <ErrorNote error={passage.error} />
      )}
    </div>
  );
}

export default function ObservatoryScreen() {
  const search = useSearch({ from: "/observatory" });
  const navigate = useNavigate({ from: "/observatory" });
  const mode: Mode = search.mode ?? (search.trace ? "replay" : "explore");
  const [gl] = useState(webglAvailable);
  const view: View = search.view ?? (gl ? "3d" : "2d");
  const setSearch = (patch: Partial<ObservatorySearch>) => navigate({ search: (s) => ({ ...s, ...patch }), replace: true });

  const { collection } = useCollection();
  const indexes = useIndexes(collection?.name);
  const [chosenIndex, setChosenIndex] = useState<string>();

  const traces = useTraces(collection?.id);
  const traceList = useMemo(() => (traces.data ?? []).filter((t) => t.kind !== "eval").slice(0, 60), [traces.data]);
  const traceId = mode === "replay" ? (search.trace ?? traceList[0]?.id) : mode === "explore" ? traceList[0]?.id : undefined;
  const trace = useTrace(traceId);

  const experiments = useExperiments();
  const expList = useMemo(
    () => (experiments.data ?? []).filter((e) => !collection || e.collection_id === collection.id).sort((a, b) => b.created_at - a.created_at),
    [experiments.data, collection],
  );
  const [experimentId, setExperimentId] = useState<string>();
  const activeExperiment = listedChoice(experimentId ?? "", expList) || expList[0]?.id;
  const detail = useExperiment(mode === "eval" ? activeExperiment : undefined);
  const [configName, setConfigName] = useState<string>();
  const result = useMemo(() => {
    const results = detail.data?.results ?? [];
    return results.find((r) => r.config_name === configName) ?? [...results].sort((a, b) => (b.metrics.recall_at_budget ?? 0) - (a.metrics.recall_at_budget ?? 0))[0];
  }, [detail.data, configName]);
  const cases = useEvalCases(mode === "eval" ? (detail.data?.experiment.eval_set_id ?? undefined) : undefined);

  const resultIndex = typeof result?.config.index_id === "string" ? result.config.index_id : undefined;
  const indexId =
    (mode === "replay" ? trace.data?.index_id : undefined) ??
    (mode === "eval" ? resultIndex : undefined) ??
    (listedChoice(chosenIndex ?? "", indexes.data) ||
      undefined) ??
    collection?.default_index_id ??
    indexes.data?.[0]?.id;

  const [methodA, setMethodA] = useState<string>();
  const [targetChoice, setTargetChoice] = useState<string>();
  const main = useProjection(indexId ?? undefined, methodA);
  const methods = main.meta.data?.methods ?? [];
  const otherIndexes = (indexes.data ?? []).filter((i) => i.id !== indexId);
  const targets = [
    ...methods.filter((m) => m !== main.meta.data?.method).map((m) => ({ value: `layout:${m}`, label: m })),
    ...otherIndexes.map((i) => ({ value: `index:${i.id}`, label: `${i.pipeline || "index"} · ${i.embedder}` })),
  ];
  const target = targets.find((t) => t.value === targetChoice) ?? targets[0];
  const targetIndex = target?.value.startsWith("index:") ? target.value.slice(6) : indexId;
  const targetMethod = target?.value.startsWith("layout:") ? target.value.slice(7) : undefined;
  const morphing = mode === "morph" && !!target;
  const second = useProjection(morphing ? (targetIndex ?? undefined) : undefined, targetMethod);

  const meta = main.meta.data;
  const buffer = main.buffer.data;
  const palette = usePalette(meta?.clusters.length ?? 1);

  const last = STAGES.length - 1;
  const [run, setRun] = useState({ trace: "", stage: last, playing: false });
  if (mode === "replay" && trace.data && run.trace !== trace.data.id) {
    const still = prefersReducedMotion();
    setRun({ trace: trace.data.id, stage: still ? last : 0, playing: !still });
  }
  const { stage, playing } = run;
  const setStage = (s: number) => setRun((r) => ({ ...r, stage: s, playing: false }));
  const togglePlay = () => setRun((r) => (r.playing ? { ...r, playing: false } : { ...r, stage: r.stage >= last ? 0 : r.stage, playing: true }));
  useEffect(() => {
    if (!playing || stage >= last) return;
    const t = setTimeout(() => setRun((r) => ({ ...r, stage: r.stage + 1, playing: r.stage + 1 < last })), 1100);
    return () => clearTimeout(t);
  }, [playing, stage, last]);

  const morph = useRef(0);
  const [mix, setMix] = useState(0);
  const animation = useRef(0);
  useEffect(() => {
    morph.current = mix;
  }, [mix]);
  useEffect(() => () => cancelAnimationFrame(animation.current), []);
  const playMorph = () => {
    cancelAnimationFrame(animation.current);
    const from = morph.current;
    const to = from >= 0.5 ? 0 : 1;
    const started = performance.now();
    const tick = (now: number) => {
      const t = prefersReducedMotion() ? 1 : Math.min(1, (now - started) / 2400);
      setMix(from + (to - from) * t);
      if (t < 1) animation.current = requestAnimationFrame(tick);
    };
    animation.current = requestAnimationFrame(tick);
  };

  const scope = `${indexId}:${mode}`;
  const [picked, setPicked] = useState<{ scope: string; focus: Focus }>({ scope, focus: NO_FOCUS });
  const pinned = picked.scope === scope ? picked.focus : NO_FOCUS;
  const selected = pinned.point;
  const focus = pinned.region;
  const pin = (next: Focus) => setPicked({ scope, focus: next });
  const setSelected = (point: number | null) => pin({ ...pinned, point });
  const toggleRegion = (region: number) => pin(pinRegion(pinned, region));
  const clearFocus = () => pin(NO_FOCUS);
  useEffect(() => {
    if (!isFocused(pinned)) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || (e.target as Element | null)?.closest?.("[role=dialog]")) return;
      setPicked({ scope, focus: NO_FOCUS });
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pinned, scope]);
  const [hover, setHover] = useState<{ index: number; x: number; y: number } | null>(null);
  const [resetKey, setResetKey] = useState(0);
  const [quality, setQuality] = useState("");
  const [pillarHover, setPillarHover] = useState<{ pillar: Pillar; x: number; y: number } | null>(null);

  const pkIndex = useMemo(() => (buffer ? indexOfPk(buffer) : new Map<number, number>()), [buffer]);
  const located = useMemo(
    () => (trace.data && trace.data.index_id === indexId ? locateHits(trace.data.hits, pkIndex) : []),
    [trace.data, indexId, pkIndex],
  );
  const evaluation = useMemo(
    () => (mode === "eval" && buffer && meta && cases.data && result?.per_case ? evalMap(buffer, meta, cases.data, result.per_case) : null),
    [mode, buffer, meta, cases.data, result],
  );
  const alignment = useMemo(() => {
    const other = second.buffer.data;
    if (!morphing || !buffer || !meta || !other || !second.meta.data) return null;
    if (targetIndex === indexId) return { positions: alignPositions(buffer, other), matched: buffer.count };
    const ids = (docs: { id: string }[]) => docs.map((d) => d.id);
    return alignByRange(buffer, ids(meta.documents), other, ids(second.meta.data.documents));
  }, [morphing, buffer, meta, second.buffer.data, second.meta.data, targetIndex, indexId]);
  const morphTarget = alignment?.positions ?? null;

  const corpus = useMemo(() => (buffer && meta ? buildCorpus(buffer, meta) : null), [buffer, meta]);
  const prefsKey = collection?.id ?? "";
  const storedPrefs = useMemo(() => (corpus ? loadPrefs(prefsKey, corpus.profile) : null), [prefsKey, corpus]);
  const [prefsOverride, setPrefsOverride] = useState<{ key: string; prefs: Prefs } | null>(null);
  const prefs = prefsOverride?.key === prefsKey ? prefsOverride.prefs : storedPrefs;
  const updatePrefs = (patch: Partial<Prefs>) => {
    if (!prefs) return;
    const next = { ...prefs, ...patch };
    savePrefs(prefsKey, next);
    setPrefsOverride({ key: prefsKey, prefs: next });
  };
  const resetPrefs = () => {
    if (!corpus) return;
    clearPrefs(prefsKey);
    setPrefsOverride({ key: prefsKey, prefs: defaultPrefs(corpus.profile) });
  };
  const [tuneOpen, setTuneOpen] = useState(wideScreen);

  const question = trace.data && located.length ? trace.data : null;
  const tiers = useMemo(
    () => (question && buffer ? relevanceTiers(buffer.count, located, citedChunks(question.claims, question.sources)) : null),
    [question, buffer, located],
  );
  const rawAnchor = useMemo(() => (buffer && located.length ? queryAnchor(buffer, located) : null), [buffer, located]);
  const shaped = view === "3d" && mode !== "morph" && !!corpus && !!prefs;
  const layoutKind = shaped ? prefs.layout : null;
  const spacing = prefs?.spacing ?? 0;
  const relevant = layoutKind === "relevance" && !!tiers && !!rawAnchor;
  const kind = layoutKind === null || (layoutKind === "relevance" && !relevant) ? "clusters" : layoutKind;
  const layout = useMemo(
    () => (corpus && layoutKind ? layoutCorpus(corpus, { kind: layoutKind, spacing, tiers, anchor: rawAnchor }) : null),
    [corpus, layoutKind, spacing, tiers, rawAnchor],
  );
  const laid = layout?.positions ?? buffer?.positions ?? null;
  const placed = useMemo(() => (buffer && laid ? { ...buffer, positions: laid } : null), [buffer, laid]);
  const budget = shaped ? detailBudget(prefs.detail, corpus.count) : null;
  const weights = useMemo(() => (laid && budget !== null ? detailWeights(laid, budget) : null), [laid, budget]);
  const colorBy = shaped && mode === "explore" ? prefs.colorBy : null;
  const tint = useMemo(() => (corpus && palette && colorBy ? tints(colorBy, corpus, palette, tiers) : null), [corpus, palette, colorBy, tiers]);
  const allCells = useMemo(() => (buffer && laid ? clusterCells(laid, buffer.clusters) : []), [buffer, laid]);

  const rendered: Rendered | null = useMemo(() => {
    if (!buffer || !meta || !palette || !placed) return null;
    const labels = clusterLabels(meta);
    const finish = (styling: Styling) => (weights ? applyDetail(styling, weights) : styling);
    const anchor = relevant ? ORIGIN : queryAnchor(placed, located);
    if (mode === "replay") {
      return { styling: finish(replayStyle(buffer, palette, located, stage)), links: replayLinks(located, stage, palette), anchor, labels: [] };
    }
    if (mode === "eval" && evaluation) {
      const target = focus !== null ? meta.clusters.find((c) => c.id === focus) : undefined;
      const centre = target && layout ? allCells.find((c) => c.id === target.id)?.centre : undefined;
      return { styling: finish(evalStyle(buffer, palette, evaluation)), links: [], anchor: centre ?? (target ? normalisePoint(target.centroid, meta.bounds) : null), labels };
    }
    if (mode === "explore" && relevant) {
      return { styling: finish(replayStyle(buffer, palette, located, last, tint)), links: replayLinks(located, last, palette), anchor, labels };
    }
    return { styling: finish(exploreStyle(buffer, palette, view === "2d" ? focus : null, tint)), links: [], anchor: null, labels: mode === "morph" ? [] : labels };
  }, [buffer, meta, palette, placed, weights, relevant, mode, view, located, stage, last, evaluation, focus, layout, allCells, tint]);

  const pillars = useMemo(() => {
    if (!evaluation || !meta) return undefined;
    return skylinePillars(evaluation, meta, layout ? new Map(allCells.map((c) => [c.id, c.centre])) : undefined);
  }, [evaluation, meta, layout, allCells]);

  const replayAnchor = mode === "replay" ? (rendered?.anchor ?? null) : null;
  const denseReach = useMemo(() => (laid && replayAnchor ? reach(laid, replayAnchor, located) : 0), [laid, replayAnchor, located]);
  const scan: Scan | null = useMemo(
    () => (replayAnchor && stage >= 1 && denseReach > 0 ? { origin: replayAnchor, radius: denseReach, key: `${traceId}:dense` } : null),
    [replayAnchor, stage, denseReach, traceId],
  );
  const core: Core | null = useMemo(() => {
    if (!replayAnchor || !trace.data) return null;
    const settled = stage === last;
    return {
      arcs: settled ? [trace.data.confidence ?? 0] : [],
      busy: playing,
      open: settled && trace.data.abstained,
    };
  }, [replayAnchor, trace.data, stage, last, playing]);

  const replayHome = useMemo<[number, number, number] | undefined>(
    () => (replayAnchor ? [replayAnchor[0], replayAnchor[1] + 0.3, replayAnchor[2] + 2.2] : undefined),
    [replayAnchor],
  );

  const figures: [string, string][] = !meta
    ? []
    : mode === "replay" && trace.data
      ? [
          ["dense", String(trace.data.hits.filter((h) => h.dense_rank != null).length)],
          ["keyword", String(trace.data.hits.filter((h) => h.keyword_rank != null).length)],
          ["packed", String(trace.data.hits.filter((h) => h.in_context).length)],
        ]
      : mode === "eval" && evaluation
        ? [
            ["found", String(evaluation.counts.found)],
            ["partial", String(evaluation.counts.partial)],
            ["missed", String(evaluation.counts.missed)],
          ]
        : [
            ["chunks", meta.count.toLocaleString()],
            ["documents", meta.documents.length.toLocaleString()],
            ["clusters", String(meta.clusters.length)],
          ];

  const threaded = (mode === "explore" || mode === "eval") && (kind === "clusters" || kind === "order");
  const threads = useMemo(() => (buffer && threaded ? { documents: buffer.documents, starts: buffer.starts } : null), [buffer, threaded]);
  const largestCluster = Math.max(1, ...(meta?.clusters.map((c) => c.size) ?? []));

  const lit = buffer && mode !== "replay" ? litFocus(pinned, hover?.index ?? null, (i) => buffer.clusters[i] ?? null) : NO_FOCUS;
  const litRegion = lit.region;
  const cells: CellShell[] | undefined = useMemo(() => {
    if (!palette || mode === "morph" || mode === "replay" || kind !== "clusters") return undefined;
    if (mode === "eval" && litRegion === null) return undefined;
    return allCells
      .filter((c) => mode === "explore" || c.id === litRegion)
      .map((c) => ({
        centre: c.centre,
        radius: c.radius,
        color: palette.clusters[c.id % palette.clusters.length] ?? palette.faint,
        weight: c.id === litRegion ? 0.75 : litRegion === null ? 0.035 : 0.015,
      }));
  }, [palette, mode, kind, litRegion, allCells]);
  const labelCount = prefs ? LABEL_COUNT[prefs.labels] : 0;
  const tags: Tag[] = useMemo(() => {
    if (!layout || !labelCount) return [];
    const rings = layout.rings.map((r) => ({ key: `ring:${r.label}`, label: r.label, centre: ORIGIN, orbit: r.radius, strong: false }));
    const groups = [...layout.groups]
      .sort((a, b) => b.weight - a.weight)
      .slice(0, labelCount)
      .map((g) => ({ key: g.key, label: g.label, centre: g.centre, orbit: 0, strong: g.region !== null && g.region === litRegion }));
    return [...rings, ...groups];
  }, [layout, labelCount, litRegion]);
  const tunable = shaped && view === "3d";
  const hoverDoc = hover && buffer && meta ? meta.documents[buffer.documents[hover.index] ?? -1] : undefined;
  const hoverCluster = hover && buffer && meta ? meta.clusters.find((c) => c.id === buffer.clusters[hover.index]) : undefined;

  const missedClusters = useMemo(() => {
    if (!evaluation || !meta) return [];
    return [...evaluation.byCluster.entries()]
      .map(([id, counts]) => ({ cluster: meta.clusters.find((c) => c.id === id), counts, total: counts.found + counts.partial + counts.missed }))
      .filter((x) => x.cluster)
      .sort((a, b) => b.counts.missed / b.total - a.counts.missed / a.total || b.counts.missed - a.counts.missed);
  }, [evaluation, meta]);

  const focusHit = (hit: Hit) => {
    const i = pkIndex.get(hit.pk ?? -1);
    if (i !== undefined) setSelected(i);
  };

  const viewport = (() => {
    if (!indexId) return <Empty icon={<Box />} title="No index yet">Add files on the Documents screen to see them here.</Empty>;
    if (main.meta.error || main.buffer.error) return <div className="p-6"><ErrorNote error={main.meta.error ?? main.buffer.error} /></div>;
    if (!rendered || !buffer || !meta) return <div className="grid size-full place-items-center text-xs text-faint animate-pulse-soft">Loading {meta?.count.toLocaleString() ?? ""} points…</div>;
    if (view === "table") return null;
    const shared = {
      styling: rendered.styling,
      links: rendered.links,
      anchor: rendered.anchor,
      selected,
      onHover: (index: number | null, x: number, y: number) => setHover(index === null ? null : { index, x, y }),
      onSelect: (point: number | null) => pin(pinPoint(pinned, point)),
    };
    return view === "2d" ? (
      <Plane label="Two-dimensional map of every chunk in the index" positions={morphTarget && mix > 0.5 ? morphTarget : buffer.positions} labels={rendered.labels} {...shared} />
    ) : (
      <Scene
        {...shared}
        positions={laid ?? buffer.positions}
        morphTarget={morphTarget}
        morph={morph}
        dark={palette?.dark ?? true}
        hovered={hover?.index ?? null}
        focus={lit}
        regions={buffer.clusters}
        envelope={mode !== "morph" && kind === "clusters"}
        cells={cells}
        threads={threads}
        reticle={selected !== null}
        scan={scan}
        core={core}
        flow={stage === last ? "in" : "out"}
        pillars={mode === "eval" ? pillars : undefined}
        tags={tags}
        rings={layout?.rings}
        home={mode === "eval" ? SKYLINE_HOME : replayHome}
        focusPillar={focus}
        onPillarHover={(pillar, x, y) => setPillarHover(pillar ? { pillar, x, y } : null)}
        onPillarPick={(p) => toggleRegion(p.id)}
        onQuality={setQuality}
        resetKey={resetKey}
        autoRotate={mode === "explore" && selected === null && focus === null}
      />
    );
  })();

  return (
    <div className="flex min-h-full flex-col md:h-full md:min-h-[560px] md:flex-row">
      <aside className="flex shrink-0 flex-col gap-5 overflow-y-auto border-b border-line md:w-72 md:border-r md:border-b-0 bg-bg/60 p-5 backdrop-blur-sm">
        <div>
          <div className="flex items-start gap-3">
            <span aria-hidden className="readout text-[2.5rem] text-faint">05</span>
            <div className="pt-1">
              <h1 className="hud-title">Observatory</h1>
              <p className="mt-2 text-xs leading-5 text-muted">The embedding space of an index, drawn from real vectors.</p>
            </div>
          </div>
          <div aria-hidden className="animate-sweep mt-4 h-px origin-left bg-line-strong" />
        </div>
        <nav className="grid gap-1" aria-label="Observatory modes">
          {MODES.map((m, i) => (
            <button
              key={m.key}
              type="button"
              onClick={() => setSearch({ mode: m.key })}
              aria-pressed={mode === m.key}
              className={cn(
                "relative flex items-start gap-2.5 border px-2.5 py-2.5 text-left transition-colors [&_svg]:mt-0.5 [&_svg]:size-4 [&_svg]:shrink-0 [&_svg]:stroke-[1.5]",
                mode === m.key ? "brackets border-line bg-raised/70 text-fg" : "border-transparent text-muted hover:bg-raised/40 hover:text-fg",
              )}
            >
              {m.icon}
              <span className="min-w-0 flex-1">
                <span className="flex items-baseline justify-between font-mono text-[0.6875rem] uppercase tracking-[0.14em]">
                  {m.label}
                  <span className="text-[0.5625rem] text-faint">0{i + 1}</span>
                </span>
                {mode === m.key && <span className="mt-1.5 block text-[0.6875rem] leading-4 text-muted">{m.hint}</span>}
              </span>
            </button>
          ))}
        </nav>

        {mode !== "replay" && mode !== "eval" && (
          <label className="grid gap-1 text-xs text-muted">
            Index
            <Select value={indexId ?? ""} onChange={(e) => setChosenIndex(e.target.value)}>
              {(indexes.data ?? []).map((i) => (
                <option key={i.id} value={i.id}>{i.pipeline || "index"} · {i.embedder} · {i.chunk_count.toLocaleString()} chunks</option>
              ))}
            </Select>
          </label>
        )}

        {mode === "replay" && traces.isSuccess && !traceList.length && <ModeEmpty mode="replay" />}

        {mode === "replay" && traceList.length > 0 && (
          <label className="grid gap-1 text-xs text-muted">
            Recorded question
            <Select value={traceId ?? ""} onChange={(e) => setSearch({ trace: e.target.value })}>
              {traceList.map((t) => (
                <option key={t.id} value={t.id}>{t.query.slice(0, 60)} · {timeAgo(t.created_at)}</option>
              ))}
            </Select>
          </label>
        )}

        {mode === "eval" && experiments.isSuccess && !expList.length && <ModeEmpty mode="eval" />}

        {mode === "eval" && expList.length > 0 && (
          <div className="grid gap-3">
            <label className="grid gap-1 text-xs text-muted">
              Experiment
              <Select value={activeExperiment ?? ""} onChange={(e) => (setExperimentId(e.target.value), setConfigName(undefined))}>
                {expList.map((e) => <option key={e.id} value={e.id}>{e.name} · {e.data_source}</option>)}
              </Select>
            </label>
            <label className="grid gap-1 text-xs text-muted">
              Configuration
              <Select value={result?.config_name ?? ""} onChange={(e) => setConfigName(e.target.value)}>
                {(detail.data?.results ?? []).map((r) => <option key={r.id} value={r.config_name}>{r.config_name}</option>)}
              </Select>
            </label>
            {detail.data && <Badge tone={detail.data.experiment.data_source === "template" ? "partial" : "neutral"} className="justify-self-start">data: {detail.data.experiment.data_source}</Badge>}
          </div>
        )}

        {mode === "morph" && (
          <div className="grid gap-3 text-xs text-muted">
            {targets.length === 0 ? (
              <p className="leading-5">
                Only one layout ({meta?.method ?? "pca"}) exists for this index and the collection has no other index. Upload a UMAP layout with{" "}
                <code className="font-mono text-fg">uv run lumen-lab umap --index {indexId?.slice(0, 8)}…</code> to morph between them.
              </p>
            ) : (
              <>
                <div className="grid gap-2">
                  <Select aria-label="From layout" value={meta?.method ?? ""} onChange={(e) => setMethodA(e.target.value)}>
                    {methods.map((m) => <option key={m}>{m}</option>)}
                  </Select>
                  <Select aria-label="To layout" value={target?.value ?? ""} onChange={(e) => setTargetChoice(e.target.value)}>
                    {targets.map((t) => <option key={t.value} value={t.value}>{t.label}</option>)}
                  </Select>
                </div>
                <Slider value={[mix]} min={0} max={1} step={0.001} onValueChange={([v]) => setMix(v ?? 0)} aria-label="Morph amount" />
                <Button size="sm" variant="ghost" onClick={playMorph} disabled={!morphTarget}>
                  <Play /> {mix >= 1 ? `back to ${meta?.method}` : `morph to ${target?.label}`}
                </Button>
                {alignment && targetIndex !== indexId && (
                  <p className="leading-5">
                    {alignment.matched.toLocaleString()} of {buffer?.count.toLocaleString()} chunks matched by document and character range; unmatched chunks stay in place.
                  </p>
                )}
                <p className="leading-5 text-faint">Points keep their identity; only the layout changes. Clusters that stay together in both are robust, not artefacts of one projection.</p>
              </>
            )}
          </div>
        )}

        <div className="mt-auto grid gap-2 text-[0.6875rem] text-muted">
          {palette && mode === "replay" && (
            <>
              <Swatch color={rgbCss(palette.dense)} label="dense only" />
              <Swatch color={rgbCss(palette.keyword)} shape="square" label="keyword only" />
              <Swatch color={rgbCss(palette.fused)} shape="diamond" label="both lists" />
              <span className="text-faint">Larger points ranked higher after fusion. The query sits at the weighted centre of its nearest chunks, which is an approximation. The thin ring is how far the dense hits reach in this projection. Spikes on the outer lattice brighten where the retrieved chunks lie.</span>
            </>
          )}
          {palette && mode === "eval" && (
            <>
              <Swatch color={rgbCss(palette.supported)} label="gold evidence found (recall ≥ 50%)" />
              <Swatch color={rgbCss(palette.partial)} label="partly packed" />
              <Swatch color={rgbCss(palette.unsupported)} label="missed" />
              <span className="text-faint">Pillars under the map are each cluster's miss rate; a tether joins each to its cluster. Click a pillar to focus it and draw its cell. Spikes on the outer lattice take the colour of the gold evidence in their direction.</span>
            </>
          )}
          {palette && (mode === "explore" || mode === "morph") && <span className="text-faint">Colour is the k-means cluster of the chunk's embedding.{mode === "explore" && " Each thread joins the chunks of one document in reading order; hover or select a point to trace its document, brightest at the start. Each wire cell sits at a cluster's mean with its root mean square spread as radius. The outer lattice encloses 98% of chunks; each spike's length is the number of chunks in that direction and its colour their mean colour."}</span>}
          {meta && (
            <span className="font-mono text-faint">
              {meta.count.toLocaleString()} chunks · {meta.documents.length} {docsLabel(meta.documents.length)} · {meta.method}
            </span>
          )}
        </div>
      </aside>

      <section className="relative h-[75svh] min-w-0 shrink-0 bg-bg md:h-auto md:flex-1 md:shrink">
        <div aria-hidden className="vignette pointer-events-none absolute inset-0" />
        <div className="absolute right-4 top-3 z-10 flex items-start gap-2">
        {tunable && <TuneToggle open={tuneOpen} onToggle={() => setTuneOpen((o) => !o)} />}
        <div className="flex border border-line bg-bg/70 p-0.5 backdrop-blur" role="group" aria-label="View">
          {([
            ["3d", <Box key="3d" />, "3D"],
            ["2d", <Grid2x2 key="2d" />, "2D"],
            ["table", <Table2 key="t" />, "Table"],
          ] as const).map(([v, icon, label]) => (
            <button
              key={v}
              type="button"
              onClick={() => setSearch({ view: v })}
              disabled={v === "3d" && !gl}
              aria-pressed={view === v}
              className={cn("flex items-center gap-1.5 px-2 py-1 font-mono text-[0.625rem] uppercase tracking-[0.14em] [&_svg]:size-3.5", view === v ? "bg-fg text-bg" : "text-muted hover:text-fg", "disabled:opacity-40")}
            >
              {icon}
              <span className="max-sm:sr-only">{label}</span>
            </button>
          ))}
        </div>
        </div>
        {tunable && tuneOpen && <TunePanel prefs={prefs} profile={corpus.profile} count={corpus.count} question={question?.query ?? null} onChange={updatePrefs} onReset={resetPrefs} />}

        {view !== "table" && figures.length > 0 && !(tunable && tuneOpen) && (
          <dl className="pointer-events-none absolute right-4 top-14 z-10 hidden gap-4 text-right md:grid">
            {figures.map(([label, value]) => (
              <Figure key={label} label={label} value={value} />
            ))}
          </dl>
        )}

        {view !== "table" ? (
          <div className="absolute inset-0">{viewport}</div>
        ) : (
          <div className="absolute inset-0 overflow-auto p-6 pt-14">
            {mode === "replay" && trace.data && palette ? (
              <ol className="brackets panel divide-y divide-line">
                {trace.data.hits.map((h) => <HitRow key={h.chunk.id} hit={h} palette={palette} onPick={() => (setSelected(pkIndex.get(h.pk ?? -1) ?? null), setSearch({ view: gl ? "3d" : "2d" }))} />)}
              </ol>
            ) : (
              <table className="w-full text-sm">
                <thead className="label-mono text-left">
                  <tr className="border-b border-line-strong">
                    <th className="py-2 pr-4 font-medium">Cluster</th>
                    <th className="py-2 pr-4 font-medium">Terms</th>
                    <th className="py-2 pr-4 text-right font-medium">Chunks</th>
                    {evaluation && <th className="py-2 text-right font-medium">Found / partial / missed</th>}
                  </tr>
                </thead>
                <tbody>
                  {[...(meta?.clusters ?? [])].sort((a, b) => b.size - a.size).map((c) => {
                    const counts = evaluation?.byCluster.get(c.id);
                    return (
                      <tr key={c.id} className="border-b border-line/60">
                        <td className="py-2 pr-4">
                          <span className="flex items-center gap-2">
                            {palette && <span className="size-2.5 rounded-full" style={{ background: rgbCss(palette.clusters[c.id % palette.clusters.length] ?? palette.faint) }} />}
                            {c.label}
                          </span>
                        </td>
                        <td className="py-2 pr-4 text-xs text-muted">{c.terms.slice(0, 6).join(", ")}</td>
                        <td className="tabular py-2 pr-4 text-right font-mono text-xs">{c.size.toLocaleString()} <span className="text-faint">({percent(c.size / Math.max(1, meta?.count ?? 1))})</span></td>
                        {evaluation && <td className="tabular py-2 text-right font-mono text-xs">{counts ? `${counts.found} / ${counts.partial} / ${counts.missed}` : "–"}</td>}
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            )}
          </div>
        )}

        {pillarHover && view === "3d" && (
          <HoverTip x={pillarHover.x} y={pillarHover.y}>
            <div className="font-medium">{pillarHover.pillar.label}</div>
            <div className="label-mono mt-1 text-muted">
              missed {pillarHover.pillar.missed} of {pillarHover.pillar.total} gold · {percent(pillarHover.pillar.missRate)}
            </div>
          </HoverTip>
        )}
        {hover && hover.index !== selected && view !== "table" && (
          <HoverTip x={hover.x} y={hover.y}>
            <div className="line-clamp-2 font-medium">{hoverDoc?.title || hoverDoc?.uri}</div>
            {hoverCluster && <div className="label-mono mt-1 truncate text-muted">{hoverCluster.label}</div>}
            <div className="label-mono mt-1">click to pin</div>
          </HoverTip>
        )}

        {view !== "table" && meta && !(mode === "replay" && trace.data) && (
          <div className="pointer-events-none absolute inset-x-4 bottom-3 z-10 flex items-end justify-between gap-3">
            <span className="label-mono">
              {meta.index_id.slice(0, 8)} · {meta.method} · {meta.count.toLocaleString()} pts{selected !== null ? ` · #${selected}` : ""}{view === "3d" && quality ? ` · render ${quality}` : ""}
            </span>
            <span className="label-mono hidden md:inline">drag · scroll · ← → ↑ ↓ · + −</span>
          </div>
        )}
        {view === "3d" && (
          <button
            type="button"
            onClick={() => setResetKey((k) => k + 1)}
            className="label-mono absolute left-4 top-3 z-10 flex items-center gap-1.5 border border-line bg-bg/70 px-2 py-1.5 backdrop-blur hover:border-line-strong hover:text-fg"
          >
            <Crosshair className="size-3" /> recentre
          </button>
        )}
        {view !== "table" && buffer && meta && isFocused(pinned) && (
          <FocusCard buffer={buffer} meta={meta} focus={pinned} onClear={clearFocus} />
        )}

        {mode === "replay" && view !== "table" && trace.data && (
          <div className="brackets absolute inset-x-6 bottom-5 z-10 border border-line bg-bg/75 p-3 backdrop-blur-md">
            <div className="mb-3 flex items-center gap-3">
              <Button size="icon" variant="outline" aria-label={playing ? "Pause" : "Play"} onClick={togglePlay}>
                {playing ? <Pause /> : <Play />}
              </Button>
              <div className="min-w-0 flex-1">
                <p className="label-mono">recorded question</p>
                <p className="truncate text-sm">{trace.data.query}</p>
              </div>
              <span className="hidden max-w-xs text-right font-mono text-[0.6875rem] leading-4 text-muted lg:block">{STAGES[stage]?.hint}</span>
            </div>
            <ol className="grid grid-cols-5 gap-px">
              {STAGES.map((s, i) => (
                <li key={s.key}>
                  <button
                    type="button"
                    onClick={() => setStage(i)}
                    aria-label={s.label}
                    aria-current={i === stage ? "step" : undefined}
                    className={cn("group w-full pt-2 text-left font-mono text-[0.625rem] uppercase tracking-[0.14em] transition-colors", i <= stage ? "text-fg" : "text-faint hover:text-muted")}
                  >
                    <span className="relative mb-2 block h-px bg-line-strong">
                      <span className={cn("absolute inset-0 origin-left bg-fg transition-transform duration-500", i <= stage ? "scale-x-100 shadow-[0_0_8px_var(--fg)]" : "scale-x-0")} />
                      <span className={cn("absolute -top-[3px] left-0 size-[7px] border border-fg bg-bg", i <= stage && "bg-fg", i === stage && "shadow-[0_0_10px_var(--fg)]")} />
                    </span>
                    <span className="flex items-baseline gap-2 pr-2">
                      <span className="text-[0.5625rem] text-faint">0{i + 1}</span>
                      <span className="hidden sm:inline">{s.label}</span>
                      {s.key === "dense" && <span className="tabular ml-auto text-faint">{trace.data.hits.filter((h) => h.dense_rank != null).length}</span>}
                      {s.key === "keyword" && <span className="tabular ml-auto text-faint">{trace.data.hits.filter((h) => h.keyword_rank != null).length}</span>}
                      {s.key === "fusion" && <span className="tabular ml-auto text-faint">{trace.data.hits.length}</span>}
                      {s.key === "packed" && <span className="tabular ml-auto text-faint">{trace.data.hits.filter((h) => h.in_context).length}</span>}
                    </span>
                  </button>
                </li>
              ))}
            </ol>
            <p className="mt-2 font-mono text-[0.6875rem] leading-4 text-muted lg:hidden">
              <span className="uppercase tracking-[0.14em] text-fg">{STAGES[stage]?.label}</span> · {STAGES[stage]?.hint}
            </p>
            {trace.data.index_id === indexId && !located.length && trace.data.hits.length > 0 && (
              <p className="mt-2 text-[0.6875rem] text-partial">This trace was recorded before hits carried chunk ids, so its points cannot be placed. Ask the question again to replay it.</p>
            )}
          </div>
        )}
      </section>

      <aside className="hidden w-80 shrink-0 overflow-y-auto border-l border-line bg-bg/60 backdrop-blur-sm xl:block">
        {selected !== null && buffer && meta ? (
          <Inspector buffer={buffer} meta={meta} index={selected} />
        ) : mode === "replay" && trace.data && palette ? (
          <div>
            <div className="border-b border-line p-4">
              <div className="hud-title">Fused hits</div>
              <p className="mt-1 text-xs text-muted">
                {trace.data.abstained ? "Abstained" : "Answered"} · confidence {formatScore(trace.data.confidence, 2)} ·{" "}
                <button type="button" className="text-fg underline underline-offset-2" onClick={() => useApp.getState().openTrace(trace.data!.id)}>open trace</button>
              </p>
            </div>
            <ol className="divide-y divide-line">{trace.data.hits.map((h) => <HitRow key={h.chunk.id} hit={h} palette={palette} onPick={() => focusHit(h)} />)}</ol>
          </div>
        ) : mode === "eval" && evaluation ? (
          <div className="space-y-4 p-4">
            <div>
              <div className="text-sm font-medium">{result?.config_name}</div>
              <p className="mt-1 text-xs text-muted">{evaluation.cases} questions; gold evidence touches {evaluation.outcomes.size.toLocaleString()} chunks.</p>
            </div>
            <div className="grid grid-cols-3 gap-2 text-center">
              {(["found", "partial", "missed"] as const).map((o) => (
                <div key={o} className="border border-line p-2">
                  <div className="readout text-2xl">{evaluation.counts[o]}</div>
                  <div className="label-mono mt-1.5">{o}</div>
                </div>
              ))}
            </div>
            <div>
              <div className="label-mono mb-2">Where misses concentrate</div>
              <ul className="space-y-1">
                {missedClusters.slice(0, 10).map(({ cluster, counts, total }) => (
                  <li key={cluster!.id}>
                    <button type="button" onClick={() => toggleRegion(cluster!.id)} className={cn("w-full rounded px-2 py-1.5 text-left text-xs hover:bg-raised/60", focus === cluster!.id && "bg-raised")}>
                      <span className="flex justify-between gap-2">
                        <span className="truncate">{cluster!.label}</span>
                        <span className="tabular shrink-0 font-mono text-faint">{counts.missed}/{total}</span>
                      </span>
                      <span className="segments mt-1.5 flex h-1 overflow-hidden bg-raised">
                        <span className="bg-supported" style={{ width: `${(counts.found / total) * 100}%` }} />
                        <span className="bg-partial" style={{ width: `${(counts.partial / total) * 100}%` }} />
                        <span className="bg-unsupported" style={{ width: `${(counts.missed / total) * 100}%` }} />
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          </div>
        ) : mode === "eval" && !expList.length ? (
          <Empty icon={<FlaskConical />} title="No experiments for this collection" />
        ) : (
          <div className="space-y-3 p-4 text-xs text-muted">
            <div className="hud-title flex items-center gap-2 text-fg"><Waypoints className="size-4 stroke-[1.5]" /> Inspector</div>
            <p>Hover a point to see its document; click to read the chunk. Drag to orbit, scroll to zoom.</p>
            {mode === "explore" && meta && (
              <ul className="space-y-1 pt-2">
                {[...meta.clusters].sort((a, b) => b.size - a.size).slice(0, 14).map((c) => (
                  <li key={c.id}>
                    <button type="button" onClick={() => toggleRegion(c.id)} className={cn("flex w-full items-center gap-2 rounded px-2 py-1 text-left hover:bg-raised/60", focus === c.id && "bg-raised text-fg")}>
                      {palette && <span className="size-2 shrink-0 rounded-full" style={{ background: rgbCss(palette.clusters[c.id % palette.clusters.length] ?? palette.faint) }} />}
                      <span className="min-w-0 flex-1">
                        <span className="block truncate">{c.label}</span>
                        <span className="mt-1 block h-px bg-line">
                          <span className="block h-px bg-fg/70" style={{ width: `${(c.size / largestCluster) * 100}%` }} />
                        </span>
                      </span>
                      <span className="tabular font-mono text-faint">{c.size}</span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
        <LearnPanel />
      </aside>
    </div>
  );
}

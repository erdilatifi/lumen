import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useNavigate, useSearch } from "@tanstack/react-router";
import { Check, FlaskConical, Info, X } from "lucide-react";
import { useMemo, useState } from "react";
import { backend } from "@/api/backend-context";
import { keys, useCalibration, useCollection, useDocument, useEvalCases, useEvalSets, useExperiment, useExperiments, useFrontier, usePrompts } from "@/api/queries";
import type { EvalCase, RiskContract, RunResult } from "@/api/types";
import { IntervalBar, ParetoChart, RiskCoverage } from "@/components/charts";
import { SpanPicker } from "@/components/span-picker";
import { listedChoice } from "@/lib/ask-form";
import { labStart } from "@/lib/lab-start";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { Select } from "@/components/ui/input";
import { Empty, ErrorNote, ScreenHeader, Skeleton, Stat } from "@/components/ui/misc";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { contractHeadline, recalibrationDue } from "@/lib/contract";
import { riskShare } from "@/lib/risk";
import { formatMs, formatScore, percent, timeAgo } from "@/lib/utils";

const METRICS = [
  { key: "recall_at_budget", label: "Recall@2k" },
  { key: "context_precision", label: "Ctx precision" },
  { key: "mrr", label: "MRR" },
  { key: "ndcg_at_10", label: "nDCG@10" },
] as const;

const SOURCES: Record<string, { tone: "supported" | "partial" | "unsupported" | "neutral"; text: string }> = {
  real: { tone: "supported", text: "Hand-written questions with hand-picked gold spans." },
  synthetic: { tone: "neutral", text: "LLM-generated questions, filtered; the blind human check of their gold spans is pending." },
  template: {
    tone: "partial",
    text: "Template fallback: questions built from sentence keywords without an LLM. They overlap the gold wording, so keyword retrieval is favoured. Use for plumbing checks, not for headline numbers.",
  },
  fixture: { tone: "unsupported", text: "Fixture data for demos and tests. Not a measurement." },
};

function DataSource({ source }: { source: string }) {
  const s = SOURCES[source] ?? { tone: "neutral" as const, text: "Unknown data source." };
  return (
    <div className="flex items-start gap-2 border-l border-fg/60 bg-raised/40 px-3 py-2 text-xs leading-5 text-muted">
      <Info className="mt-0.5 size-3.5 shrink-0" />
      <span>
        Data source <Badge tone={s.tone}>{source}</Badge> {s.text}
      </span>
    </div>
  );
}

function Leaderboard({ results, metric, setMetric }: { results: RunResult[]; metric: string; setMetric: (m: string) => void }) {
  const sorted = [...results].sort((a, b) => (b.metrics[metric] ?? 0) - (a.metrics[metric] ?? 0));
  const best = sorted[0];
  return (
    <div className="overflow-x-auto">
      <table className="w-full text-sm">
        <thead className="label-mono text-left">
          <tr className="border-b border-line-strong">
            <th className="py-2 pr-4 font-medium">Config</th>
            {METRICS.map((m) => (
              <th key={m.key} className="py-2 pr-4 font-medium">
                <button type="button" onClick={() => setMetric(m.key)} className={metric === m.key ? "text-fg" : "hover:text-fg"}>
                  {m.label} {metric === m.key && "↓"}
                </button>
              </th>
            ))}
            <th className="py-2 pr-4 text-right font-medium">p50</th>
            <th className="py-2 text-right font-medium">p95</th>
          </tr>
        </thead>
        <tbody>
          {sorted.map((r) => {
            const overlapsBest = best && r !== best && (r.intervals[metric]?.high ?? 0) >= (best.intervals[metric]?.low ?? 1);
            return (
              <tr key={r.id} className="border-b border-line/60 transition-colors hover:bg-raised/40">
                <td className="py-2 pr-4">
                  <div className="font-mono text-xs">{r.config_name}</div>
                  {r === best && <Badge tone="dense" className="mt-1">best</Badge>}
                  {overlapsBest && <span className="mt-1 block text-[0.625rem] text-faint">interval overlaps best</span>}
                </td>
                {METRICS.map((m) => {
                  const iv = r.intervals[m.key];
                  const v = r.metrics[m.key] ?? 0;
                  return (
                    <td key={m.key} className="py-2 pr-4">
                      <div className="tabular font-mono text-xs">{formatScore(v)}</div>
                      {iv && <IntervalBar value={v} low={iv.low} high={iv.high} />}
                      {iv && <div className="tabular font-mono text-[0.625rem] text-faint">[{formatScore(iv.low, 2)}, {formatScore(iv.high, 2)}]</div>}
                    </td>
                  );
                })}
                <td className="tabular py-2 pr-4 text-right font-mono text-xs">{formatMs(r.latency_p50_ms)}</td>
                <td className="tabular py-2 text-right font-mono text-xs">{formatMs(r.latency_p95_ms)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <p className="mt-2 text-xs text-faint">n = {best?.intervals[metric]?.n ?? "–"} answerable questions. Intervals are bootstrap 95%; configurations whose intervals overlap the best are not shown to be worse.</p>
    </div>
  );
}

type Cause = "not retrieved" | "retrieved but not packed" | "partly packed";

function causeOf(row: { mrr?: number; recall_at_budget?: number }): Cause | null {
  if (row.recall_at_budget == null || row.recall_at_budget >= 0.5) return null;
  if (!row.mrr) return "not retrieved";
  return row.recall_at_budget === 0 ? "retrieved but not packed" : "partly packed";
}

const causeHelp: Record<Cause, string> = {
  "not retrieved": "No retrieved chunk touches the gold span. An embedding or keyword problem.",
  "retrieved but not packed": "The gold chunk was retrieved but fell outside the token budget. A ranking or budget problem.",
  "partly packed": "Some of the gold span made it into the context, under half of it.",
};

function Failures({ result, cases }: { result?: RunResult; cases: EvalCase[] }) {
  const byId = useMemo(() => new Map(cases.map((c) => [c.id, c])), [cases]);
  const groups = useMemo(() => {
    const out = new Map<Cause, { row: NonNullable<RunResult["per_case"]>[number]; c?: EvalCase }[]>();
    for (const row of result?.per_case ?? []) {
      const cause = causeOf(row);
      if (!cause) continue;
      out.set(cause, [...(out.get(cause) ?? []), { row, c: byId.get(row.case_id) }]);
    }
    return out;
  }, [result, byId]);
  if (!result) return <Empty title="Pick an experiment" />;
  if (!result.per_case) return <Empty title="No per-case results stored for this run" />;
  return (
    <div className="space-y-6">
      <p className="text-sm text-muted">
        Questions where {result.config_name} put less than half of the gold span into the context, grouped by where it went wrong.
      </p>
      {[...groups.entries()].map(([cause, items]) => (
        <section key={cause}>
          <h3 className="hud-title flex items-center gap-3">
            {cause} <Badge>{items.length}</Badge>
          </h3>
          <p className="mb-2 text-xs text-faint">{causeHelp[cause]}</p>
          <ul className="brackets panel divide-y divide-line">
            {items.slice(0, 25).map(({ row, c }) => (
              <li key={row.case_id} className="flex items-center gap-3 px-3 py-2 text-sm">
                <span className="min-w-0 flex-1 truncate">{c?.question ?? row.case_id}</span>
                <Badge>{row.kind}</Badge>
                <span className="tabular font-mono text-[0.6875rem] text-faint">recall {formatScore(row.recall_at_budget, 2)} · mrr {formatScore(row.mrr, 2)}</span>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {groups.size === 0 && <Empty title="No failures under 50% recall" />}
    </div>
  );
}

function Review({ setId }: { setId: string }) {
  const cases = useEvalCases(setId);
  const client = useQueryClient();
  const [cursor, setCursor] = useState(0);
  const [picked, setPicked] = useState<{ start: number; end: number } | null>(null);
  const pending = (cases.data ?? []).filter((c) => c.review === "pending" && c.gold_spans.length > 0);
  const current = pending[cursor % pending.length];
  const span = current?.gold_spans[0];
  const doc = useDocument(span?.document_id);
  const reviewed = (cases.data ?? []).filter((c) => c.review !== "pending");
  const rejected = reviewed.filter((c) => c.review === "rejected").length;
  const save = useMutation({
    mutationFn: (verdict: "accepted" | "rejected") =>
      backend().patchCase(current!.id, {
        review: verdict,
        ...(picked && span ? { gold_spans: [{ ...span, ...picked }] } : {}),
      }),
    onSuccess: () => {
      setPicked(null);
      client.invalidateQueries({ queryKey: keys.evalCases(setId) });
    },
  });
  if (cases.isLoading) return <Skeleton className="h-64" />;
  return (
    <div className="space-y-4">
      <div className="grid grid-cols-3 gap-4">
        <Stat label="Reviewed" value={`${reviewed.length} / ${cases.data?.length ?? 0}`} hint={`${percent(reviewed.length / Math.max(1, cases.data?.length ?? 1))} (target ≥ 10%)`} />
        <Stat label="Rejected" value={rejected} hint={reviewed.length ? `${percent(rejected / reviewed.length)} rejection rate` : "–"} />
        <Stat label="Pending" value={pending.length} />
      </div>
      {!current ? (
        <Empty icon={<Check />} title="Review queue is empty" />
      ) : (
        <Card>
          <CardHeader>
            <CardTitle className="min-w-0 truncate">{current.question}</CardTitle>
            <div className="flex gap-1.5">
              <Badge>{current.kind}</Badge>
              <Badge>{current.source}</Badge>
              <Badge>{current.split}</Badge>
            </div>
          </CardHeader>
          <CardBody className="space-y-3">
            {doc.data ? (
              <SpanPicker text={doc.data.text} spans={[picked ?? span!]} onPick={backend().mode === "live" ? setPicked : undefined} radius={700} />
            ) : (
              <Skeleton className="h-40" />
            )}
            <div className="flex flex-wrap items-center gap-2">
              <Button size="sm" onClick={() => save.mutate("accepted")} disabled={backend().mode === "replay"}>
                <Check /> Accept{picked && " with new span"}
              </Button>
              <Button size="sm" variant="danger" onClick={() => save.mutate("rejected")} disabled={backend().mode === "replay"}>
                <X /> Reject
              </Button>
              <Button size="sm" variant="ghost" onClick={() => (setPicked(null), setCursor((c) => c + 1))}>Skip</Button>
              <span className="ml-auto font-mono text-[0.6875rem] text-faint">{doc.data?.document.uri}</span>
            </div>
            <ErrorNote error={save.error} />
          </CardBody>
        </Card>
      )}
    </div>
  );
}

function Calibration() {
  const { collection } = useCollection();
  const c = useCalibration(collection?.id).data;
  if (!c) return <Skeleton className="h-48" />;
  return (
    <div className="grid gap-6 lg:grid-cols-[1fr_320px]">
      <Card>
        <CardHeader>
          <CardTitle>Risk–coverage</CardTitle>
          {c.calibrated ? <Badge tone="supported">calibrated</Badge> : <Badge tone="partial">defaults, not calibrated</Badge>}
        </CardHeader>
        <CardBody>
          {c.curve && c.curve.length > 1 ? (
            <RiskCoverage curve={c.curve} target={c.target_risk} share={riskShare(c.risk_kind)} chosen={c.threshold} />
          ) : (
            <Empty title="No calibration curve yet">
              Run <code className="font-mono">lumen-lab calibrate</code> on a labelled split; it fits the confidence model, picks the threshold for your risk target and uploads the curve.
            </Empty>
          )}
        </CardBody>
      </Card>
      <Card>
        <CardHeader><CardTitle>Current decision rule</CardTitle></CardHeader>
        <CardBody className="space-y-2 font-mono text-xs">
          <div className="flex justify-between"><span className="text-faint">target risk</span><span>{percent(c.target_risk)} {riskShare(c.risk_kind)}</span></div>
          <div className="flex justify-between"><span className="text-faint">threshold</span><span>{formatScore(c.threshold, 3)}</span></div>
          <div className="flex justify-between"><span className="text-faint">retrieval floor</span><span>{formatScore(c.retrieval_floor, 3)}</span></div>
          <div className="flex justify-between gap-4"><span className="text-faint">weights</span><span>top {formatScore(c.w_top, 2)} · gap {formatScore(c.w_gap, 2)} · cov {formatScore(c.w_coverage, 2)}</span></div>
          <div className="flex justify-between"><span className="text-faint">bias</span><span>{formatScore(c.bias, 2)}</span></div>
          <div className="flex justify-between"><span className="text-faint">cases</span><span>{c.calibration_cases}</span></div>
          <p className="pt-2 font-sans text-[0.6875rem] leading-5 text-muted">
            {c.risk_kind !== "selective" && "Risk counts wrong answers over all questions, including refused ones, so the wrong share among answered questions is higher. "}
            The guarantee holds only for questions like the calibration set. With about 150 cases the bound is loose; the upper curve shows it.
          </p>
        </CardBody>
      </Card>
      <ContractCard contract={c.contract ?? undefined} />
    </div>
  );
}

function ContractCard({ contract }: { contract?: RiskContract }) {
  if (!contract) {
    return (
      <Card className="lg:col-span-2">
        <CardHeader><CardTitle>Risk contract</CardTitle><Badge tone="neutral">none</Badge></CardHeader>
        <CardBody>
          <Empty title="No risk contract for this collection">
            Fit one with <code className="font-mono">lumen-lab risk-contract</code> and attach it with <code className="font-mono">lumen-lab contract-publish</code>.
          </Empty>
        </CardBody>
      </Card>
    );
  }
  const { due, overdue } = recalibrationDue(contract);
  return (
    <Card className="lg:col-span-2">
      <CardHeader>
        <CardTitle>Risk contract</CardTitle>
        {contract.threshold == null ? <Badge tone="unsupported">no guarantee</Badge> : <Badge tone="supported">certified</Badge>}
        {overdue && <Badge tone="partial">recalibration due</Badge>}
      </CardHeader>
      <CardBody className="space-y-3">
        <p className="text-sm font-medium">{contractHeadline(contract)}</p>
        <p className="text-sm leading-6 text-muted">{contract.guarantee}</p>
        <dl className="grid gap-x-6 gap-y-1 font-mono text-xs sm:grid-cols-2">
          <div className="flex justify-between"><dt className="text-faint">counts as a failure</dt><dd className="text-right font-sans">{contract.failure}</dd></div>
          <div className="flex justify-between"><dt className="text-faint">cost of a wrong answer</dt><dd>{formatScore(contract.cost_ratio, 1)}× an unanswered one</dd></div>
          <div className="flex justify-between"><dt className="text-faint">calibrated on</dt><dd>{contract.calibration_run} · {contract.questions} questions</dd></div>
          <div className="flex justify-between"><dt className="text-faint">recalibrate</dt><dd>by {due.toISOString().slice(0, 10)} or after {percent(contract.recalibrate_corpus_change)} of documents change</dd></div>
        </dl>
        <p className="text-[0.6875rem] leading-5 text-muted">Holds only if: {contract.assumption}</p>
      </CardBody>
    </Card>
  );
}

function Prompts() {
  const prompts = usePrompts();
  if (prompts.isLoading) return <Skeleton className="h-48" />;
  if (!prompts.data?.length) return <Empty title="No prompt versions recorded yet" />;
  return (
    <ul className="space-y-3">
      {(prompts.data ?? []).map((p) => (
        <li key={`${p.name}-${p.version}`}>
          <Card>
            <CardHeader>
              <CardTitle className="font-mono">{p.name} v{p.version}</CardTitle>
              <span className="font-mono text-[0.6875rem] text-faint">{p.content_hash.slice(0, 12)} · {timeAgo(p.created_at)}</span>
            </CardHeader>
            <pre className="max-h-64 overflow-auto whitespace-pre-wrap p-4 font-mono text-[0.6875rem] text-muted">{p.body}</pre>
          </Card>
        </li>
      ))}
    </ul>
  );
}

export default function LabScreen() {
  const search = useSearch({ from: "/lab" });
  const navigate = useNavigate({ from: "/lab" });
  const { collection } = useCollection();
  const experiments = useExperiments();
  const list = useMemo(
    () => [...(experiments.data ?? [])].filter((e) => !collection || e.collection_id === collection.id).sort((a, b) => b.created_at - a.created_at),
    [experiments.data, collection],
  );
  const linked = experiments.data ? listedChoice(search.experiment ?? "", list) : search.experiment;
  const experimentId = linked || list[0]?.id;
  const detail = useExperiment(experimentId);
  const [metric, setMetric] = useState("recall_at_budget");
  const frontier = useFrontier(experimentId, metric);
  const sets = useEvalSets(collection?.id);
  const [setId, setSetId] = useState<string>();
  const activeSet = listedChoice(setId ?? "", sets.data) || (detail.data?.experiment.eval_set_id ?? sets.data?.[0]?.id);
  const cases = useEvalCases(detail.data?.experiment.eval_set_id ?? undefined);
  const [failConfig, setFailConfig] = useState<string>();
  const results = detail.data?.results ?? [];
  const failResult = results.find((r) => r.config_name === failConfig) ?? [...results].sort((a, b) => (b.metrics.recall_at_budget ?? 0) - (a.metrics.recall_at_budget ?? 0))[0];

  const noExperiments = (
    <Empty icon={<FlaskConical />} title="No experiments yet">
      {sets.data?.length ? "Score retrieval on an eval set" : "Make an eval set, then score retrieval on it"}, from <code className="font-mono">python/</code>:
      {labStart(collection?.name ?? "docs", sets.data ?? []).map((command) => (
        <code key={command} className="mt-2 block font-mono">
          {command}
        </code>
      ))}
    </Empty>
  );

  return (
    <div className="mx-auto max-w-[1480px] space-y-6 px-6 py-6">
      <ScreenHeader index="06" title="Lab" caption="Test sets, experiments, the Pareto frontier, failures and calibration.">
        <Stat label="Experiments" value={list.length} />
        <Stat label="Configurations" value={results.length || "–"} />
        <Stat label="Eval sets" value={sets.data?.length ?? "–"} />
        <label className="label-mono grid gap-1.5">
          Experiment
          <Select className="w-72 font-sans text-xs normal-case tracking-normal text-fg" value={experimentId ?? ""} disabled={!list.length} onChange={(e) => navigate({ search: (s) => ({ ...s, experiment: e.target.value }) })}>
            {!list.length && <option value="">No experiments yet</option>}
            {list.map((e) => (
              <option key={e.id} value={e.id}>
                {e.name} · {e.data_source} · {timeAgo(e.created_at)}
              </option>
            ))}
          </Select>
        </label>
      </ScreenHeader>

      <Tabs value={search.tab ?? "leaderboard"} onValueChange={(tab) => navigate({ search: (s) => ({ ...s, tab }) })}>
        <TabsList>
          <TabsTrigger value="leaderboard">Leaderboard</TabsTrigger>
          <TabsTrigger value="pareto">Pareto</TabsTrigger>
          <TabsTrigger value="failures">Failures</TabsTrigger>
          <TabsTrigger value="review">Test sets</TabsTrigger>
          <TabsTrigger value="calibration">Calibration</TabsTrigger>
          <TabsTrigger value="prompts">Prompts</TabsTrigger>
        </TabsList>

        <TabsContent value="leaderboard" className="space-y-4">
          {!experimentId ? (
            noExperiments
          ) : detail.isLoading ? (
            <Skeleton className="h-64" />
          ) : detail.data ? (
            <>
              <DataSource source={detail.data.experiment.data_source} />
              {detail.data.experiment.notes && <p className="text-sm text-muted">{detail.data.experiment.notes}</p>}
              <Leaderboard results={results} metric={metric} setMetric={setMetric} />
            </>
          ) : (
            <ErrorNote error={detail.error} />
          )}
        </TabsContent>

        <TabsContent value="pareto" className="space-y-3">
          {!experimentId ? (
            noExperiments
          ) : (
            <>
              <div className="flex items-center gap-2 text-xs text-muted">
                Quality metric
                <Select className="h-7 w-44 text-xs" value={metric} onChange={(e) => setMetric(e.target.value)}>
                  {METRICS.map((m) => <option key={m.key} value={m.key}>{m.label}</option>)}
                </Select>
              </div>
              {frontier.data ? <ParetoChart points={frontier.data} metric={metric} /> : <Skeleton className="h-72" />}
            </>
          )}
        </TabsContent>

        <TabsContent value="failures" className="space-y-3">
          {!experimentId ? (
            noExperiments
          ) : (
            <>
              <Select className="w-72 text-xs" aria-label="Configuration" value={failResult?.config_name ?? ""} onChange={(e) => setFailConfig(e.target.value)}>
                {results.map((r) => <option key={r.id} value={r.config_name}>{r.config_name}</option>)}
              </Select>
              <Failures result={failResult} cases={cases.data ?? []} />
            </>
          )}
        </TabsContent>

        <TabsContent value="review" className="space-y-4">
          <div className="flex flex-wrap items-center gap-3">
            <Select className="w-80 text-xs" aria-label="Eval set" value={activeSet ?? ""} onChange={(e) => setSetId(e.target.value)}>
              {(sets.data ?? []).map((s) => <option key={s.id} value={s.id}>{s.name} · {s.case_count} cases</option>)}
            </Select>
            <span className="text-xs text-faint">Select text in the passage to move the gold span, then accept or reject.</span>
          </div>
          {activeSet ? <Review key={activeSet} setId={activeSet} /> : <Empty title="No eval sets for this collection" />}
        </TabsContent>

        <TabsContent value="calibration"><Calibration /></TabsContent>
        <TabsContent value="prompts"><Prompts /></TabsContent>
      </Tabs>
    </div>
  );
}

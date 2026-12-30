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
import { LAB_TEXT } from "@/text/lab";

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
        {LAB_TEXT.dataSource} <Badge tone={s.tone}>{source}</Badge> {s.text}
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
            <th className="py-2 pr-4 font-medium">{LAB_TEXT.config}</th>
            {METRICS.map((m) => (
              <th key={m.key} className="py-2 pr-4 font-medium">
                <button type="button" onClick={() => setMetric(m.key)} className={metric === m.key ? "text-fg" : "hover:text-fg"}>
                  {m.label} {metric === m.key && "↓"}
                </button>
              </th>
            ))}
            <th className="py-2 pr-4 text-right font-medium">{LAB_TEXT.p50}</th>
            <th className="py-2 text-right font-medium">{LAB_TEXT.p95}</th>
          </tr>
        </thead>
        <tbody>
          {sorted.map((r) => {
            const overlapsBest = best && r !== best && (r.intervals[metric]?.high ?? 0) >= (best.intervals[metric]?.low ?? 1);
            return (
              <tr key={r.id} className="border-b border-line/60 transition-colors hover:bg-raised/40">
                <td className="py-2 pr-4">
                  <div className="font-mono text-xs">{r.config_name}</div>
                  {r === best && <Badge tone="dense" className="mt-1">{LAB_TEXT.best}</Badge>}
                  {overlapsBest && <span className="mt-1 block text-[0.625rem] text-faint">{LAB_TEXT.intervalOverlapsBest}</span>}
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
      <p className="mt-2 text-xs text-faint">{LAB_TEXT.intervals(best?.intervals[metric]?.n ?? "–")}</p>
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
  if (!result) return <Empty title={LAB_TEXT.pickAnExperiment} />;
  if (!result.per_case) return <Empty title={LAB_TEXT.noPerCaseResults} />;
  return (
    <div className="space-y-6">
      <p className="text-sm text-muted">
        {LAB_TEXT.misses(result.config_name)}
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
                <span className="tabular font-mono text-[0.6875rem] text-faint">{LAB_TEXT.recallMrr(formatScore(row.recall_at_budget, 2), formatScore(row.mrr, 2))}</span>
              </li>
            ))}
          </ul>
        </section>
      ))}
      {groups.size === 0 && <Empty title={LAB_TEXT.noFailuresUnder50} />}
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
        <Stat label={LAB_TEXT.reviewed} value={`${reviewed.length} / ${cases.data?.length ?? 0}`} hint={LAB_TEXT.ofTarget(percent(reviewed.length / Math.max(1, cases.data?.length ?? 1)))} />
        <Stat label={LAB_TEXT.rejected} value={rejected} hint={reviewed.length ? LAB_TEXT.rejectionRate(percent(rejected / reviewed.length)) : "–"} />
        <Stat label={LAB_TEXT.pending} value={pending.length} />
      </div>
      {!current ? (
        <Empty icon={<Check />} title={LAB_TEXT.reviewQueueIsEmpty} />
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
                <Check /> {picked ? LAB_TEXT.acceptNewSpan : LAB_TEXT.accept}
              </Button>
              <Button size="sm" variant="danger" onClick={() => save.mutate("rejected")} disabled={backend().mode === "replay"}>
                <X />{" "}{LAB_TEXT.reject}
              </Button>
              <Button size="sm" variant="ghost" onClick={() => (setPicked(null), setCursor((c) => c + 1))}>{LAB_TEXT.skip}</Button>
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
          <CardTitle>{LAB_TEXT.riskCoverage}</CardTitle>
          {c.calibrated ? <Badge tone="supported">{LAB_TEXT.calibrated}</Badge> : <Badge tone="partial">{LAB_TEXT.defaultsNotCalibrated}</Badge>}
        </CardHeader>
        <CardBody>
          {c.curve && c.curve.length > 1 ? (
            <RiskCoverage curve={c.curve} target={c.target_risk} share={riskShare(c.risk_kind)} chosen={c.threshold} />
          ) : (
            <Empty title={LAB_TEXT.noCalibrationCurveYet}>
              {LAB_TEXT.run}{" "}<code className="font-mono">lumen-lab calibrate</code>{" "}{LAB_TEXT.onALabelledSplit}
            </Empty>
          )}
        </CardBody>
      </Card>
      <Card>
        <CardHeader><CardTitle>{LAB_TEXT.currentDecisionRule}</CardTitle></CardHeader>
        <CardBody className="space-y-2 font-mono text-xs">
          <div className="flex justify-between"><span className="text-faint">{LAB_TEXT.targetRisk}</span><span>{percent(c.target_risk)} {riskShare(c.risk_kind)}</span></div>
          <div className="flex justify-between"><span className="text-faint">{LAB_TEXT.threshold}</span><span>{formatScore(c.threshold, 3)}</span></div>
          <div className="flex justify-between"><span className="text-faint">{LAB_TEXT.retrievalFloor}</span><span>{formatScore(c.retrieval_floor, 3)}</span></div>
          <div className="flex justify-between gap-4"><span className="text-faint">{LAB_TEXT.weights}</span><span>{LAB_TEXT.weightsLine(formatScore(c.w_top, 2), formatScore(c.w_gap, 2), formatScore(c.w_coverage, 2))}</span></div>
          <div className="flex justify-between"><span className="text-faint">{LAB_TEXT.bias}</span><span>{formatScore(c.bias, 2)}</span></div>
          <div className="flex justify-between"><span className="text-faint">{LAB_TEXT.cases}</span><span>{c.calibration_cases}</span></div>
          <p className="pt-2 font-sans text-[0.6875rem] leading-5 text-muted">
            {c.risk_kind !== "selective" && LAB_TEXT.riskCounts}
            {LAB_TEXT.guarantee}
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
        <CardHeader><CardTitle>{LAB_TEXT.riskContract}</CardTitle><Badge tone="neutral">{LAB_TEXT.none}</Badge></CardHeader>
        <CardBody>
          <Empty title={LAB_TEXT.noRiskContractFor}>
            {LAB_TEXT.fitOneWith}{" "}<code className="font-mono">lumen-lab risk-contract</code>{" "}{LAB_TEXT.andAttachItWith}{" "}<code className="font-mono">lumen-lab contract-publish</code>.
          </Empty>
        </CardBody>
      </Card>
    );
  }
  const { due, overdue } = recalibrationDue(contract);
  return (
    <Card className="lg:col-span-2">
      <CardHeader>
        <CardTitle>{LAB_TEXT.riskContract}</CardTitle>
        {contract.threshold == null ? <Badge tone="unsupported">{LAB_TEXT.noGuarantee}</Badge> : <Badge tone="supported">{LAB_TEXT.certified}</Badge>}
        {overdue && <Badge tone="partial">{LAB_TEXT.recalibrationDue}</Badge>}
      </CardHeader>
      <CardBody className="space-y-3">
        <p className="text-sm font-medium">{contractHeadline(contract)}</p>
        <p className="text-sm leading-6 text-muted">{contract.guarantee}</p>
        <dl className="grid gap-x-6 gap-y-1 font-mono text-xs sm:grid-cols-2">
          <div className="flex justify-between"><dt className="text-faint">{LAB_TEXT.countsAsAFailure}</dt><dd className="text-right font-sans">{contract.failure}</dd></div>
          <div className="flex justify-between"><dt className="text-faint">{LAB_TEXT.costOfAWrong}</dt><dd>{LAB_TEXT.timesUnanswered(formatScore(contract.cost_ratio, 1))}</dd></div>
          <div className="flex justify-between"><dt className="text-faint">{LAB_TEXT.calibratedOn}</dt><dd>{LAB_TEXT.calibratedBy(contract.calibration_run, contract.questions)}</dd></div>
          <div className="flex justify-between"><dt className="text-faint">{LAB_TEXT.recalibrate}</dt><dd>{LAB_TEXT.recalibrateBy(due.toISOString().slice(0, 10), percent(contract.recalibrate_corpus_change))}</dd></div>
        </dl>
        <p className="text-[0.6875rem] leading-5 text-muted">{LAB_TEXT.holdsOnlyIf(contract.assumption)}</p>
      </CardBody>
    </Card>
  );
}

function Prompts() {
  const prompts = usePrompts();
  if (prompts.isLoading) return <Skeleton className="h-48" />;
  if (!prompts.data?.length) return <Empty title={LAB_TEXT.noPromptVersionsRecorded} />;
  return (
    <ul className="space-y-3">
      {(prompts.data ?? []).map((p) => (
        <li key={`${p.name}-${p.version}`}>
          <Card>
            <CardHeader>
              <CardTitle className="font-mono">{LAB_TEXT.version(p.name, p.version)}</CardTitle>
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
    <Empty icon={<FlaskConical />} title={LAB_TEXT.noExperimentsYet}>
      {sets.data?.length ? LAB_TEXT.scoreRetrievalOnAn : LAB_TEXT.makeAnEvalSet}{LAB_TEXT.from} <code className="font-mono">python/</code>:
      {labStart(collection?.name ?? "docs", sets.data ?? []).map((command) => (
        <code key={command} className="mt-2 block font-mono">
          {command}
        </code>
      ))}
    </Empty>
  );

  return (
    <div className="mx-auto max-w-[1480px] space-y-6 px-6 py-6">
      <ScreenHeader index="06" title={LAB_TEXT.lab} caption={LAB_TEXT.testSetsExperimentsThe}>
        <Stat label={LAB_TEXT.experiments} value={list.length} />
        <Stat label={LAB_TEXT.configurations} value={results.length || "–"} />
        <Stat label={LAB_TEXT.evalSets} value={sets.data?.length ?? "–"} />
        <label className="label-mono grid gap-1.5">
          {LAB_TEXT.experiment}
          <Select className="w-72 font-sans text-xs normal-case tracking-normal text-fg" value={experimentId ?? ""} disabled={!list.length} onChange={(e) => navigate({ search: (s) => ({ ...s, experiment: e.target.value }) })}>
            {!list.length && <option value="">{LAB_TEXT.noExperimentsYet}</option>}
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
          <TabsTrigger value="leaderboard">{LAB_TEXT.leaderboard}</TabsTrigger>
          <TabsTrigger value="pareto">{LAB_TEXT.pareto}</TabsTrigger>
          <TabsTrigger value="failures">{LAB_TEXT.failures}</TabsTrigger>
          <TabsTrigger value="review">{LAB_TEXT.testSets}</TabsTrigger>
          <TabsTrigger value="calibration">{LAB_TEXT.calibration}</TabsTrigger>
          <TabsTrigger value="prompts">{LAB_TEXT.prompts}</TabsTrigger>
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
                {LAB_TEXT.qualityMetric}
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
              <Select className="w-72 text-xs" aria-label={LAB_TEXT.configuration} value={failResult?.config_name ?? ""} onChange={(e) => setFailConfig(e.target.value)}>
                {results.map((r) => <option key={r.id} value={r.config_name}>{r.config_name}</option>)}
              </Select>
              <Failures result={failResult} cases={cases.data ?? []} />
            </>
          )}
        </TabsContent>

        <TabsContent value="review" className="space-y-4">
          <div className="flex flex-wrap items-center gap-3">
            <Select className="w-80 text-xs" aria-label={LAB_TEXT.evalSet} value={activeSet ?? ""} onChange={(e) => setSetId(e.target.value)}>
              {(sets.data ?? []).map((s) => <option key={s.id} value={s.id}>{LAB_TEXT.cases2(s.name, s.case_count)}</option>)}
            </Select>
            <span className="text-xs text-faint">{LAB_TEXT.selectTextInThe}</span>
          </div>
          {activeSet ? <Review key={activeSet} setId={activeSet} /> : <Empty title={LAB_TEXT.noEvalSetsFor} />}
        </TabsContent>

        <TabsContent value="calibration"><Calibration /></TabsContent>
        <TabsContent value="prompts"><Prompts /></TabsContent>
      </Tabs>
    </div>
  );
}

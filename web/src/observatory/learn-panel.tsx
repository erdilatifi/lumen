import type { DisplayStatus, LearnInterval, LearnStatus, ScopeStatus } from "@/api/types";
import { useCollections, useLearnStatus } from "@/api/queries";
import { SectionTitle } from "@/components/ui/misc";
import { cn, percent, timeAgo } from "@/lib/utils";

const range = (i: LearnInterval) => `${percent(i.lower)} – ${percent(i.upper)}`;

function CutLine({ scope }: { scope: ScopeStatus }) {
  const at = (v: number) => `${Math.max(0, Math.min(1, v)) * 100}%`;
  return (
    <div className="relative my-3 h-3" role="img" aria-label={`shipped cut ${scope.global_cut.toFixed(2)}, champion cut ${scope.cut.toFixed(2)}, certified ${scope.certified_cut.toFixed(2)}`}>
      <span className="absolute inset-x-0 top-1.5 h-px bg-line-strong" />
      <span className="absolute top-0 h-3 w-px bg-faint" style={{ left: at(scope.global_cut) }} />
      <span className="absolute top-0 h-3 w-px border-l border-dashed border-muted" style={{ left: at(scope.certified_cut) }} />
      <span className="absolute top-0.5 size-2 -translate-x-1/2 border border-fg bg-fg" style={{ left: at(scope.cut) }} />
    </div>
  );
}

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-3">
      <dt className="label-mono">{label}</dt>
      <dd className="tabular font-mono text-xs">{value}</dd>
    </div>
  );
}

const hiddenBecause: Record<string, string> = {
  too_few_labels: "needs 50 labels",
  waiting_for_fit: "waiting for the next fit",
  too_few_answers: "labels cover too few answers",
  one_class: "all labels agree",
  slope_not_positive: "score does not track the labels",
  no_proven_gain: "no gain over the raw score",
};

function Display({ display, name }: { display: DisplayStatus; name: string }) {
  return (
    <div className="mt-3 border-t border-line pt-2">
      <dl className="space-y-1">
        <Row label="chance supported" value={display.shown ? "shown" : "not shown"} />
        {!display.shown && <Row label="reason" value={hiddenBecause[display.reason ?? ""] ?? display.reason ?? "no fit yet"} />}
        <Row label="labels so far" value={String(display.labels)} />
        {display.waiting > 0 && <Row label="waiting for a decision" value={String(display.waiting)} />}
        {display.fitted_at != null && <Row label="last fit" value={timeAgo(display.fitted_at)} />}
      </dl>
      {display.reliability.length > 0 && (
        <table aria-label={`Reliability of ${name}`} className="tabular mt-2 w-full font-mono text-xs">
          <thead>
            <tr className="label-mono text-left">
              <th scope="col" className="font-normal">chance range</th>
              <th scope="col" className="text-right font-normal">labels</th>
              <th scope="col" className="text-right font-normal">chance</th>
              <th scope="col" className="text-right font-normal">supported</th>
            </tr>
          </thead>
          <tbody>
            {display.reliability.map((b) => (
              <tr key={b.from} className="border-t border-line">
                <td>{`${b.from.toFixed(2)} – ${b.to.toFixed(2)}`}</td>
                <td className="text-right">{b.labels}</td>
                <td className="text-right">{b.labels > 0 ? percent(b.mean_probability) : "–"}</td>
                <td className="text-right">{b.labels > 0 ? percent(b.supported / b.labels) : "–"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

function Scope({ scope, name }: { scope: ScopeStatus; name: string }) {
  const latest = scope.alarms[0];
  return (
    <li className="border-t border-line py-3 first:border-t-0">
      <div className="flex items-baseline justify-between gap-3">
        <span className="label-mono truncate text-fg">{name}</span>
        {scope.boosted && <span className="label-mono border border-line-strong px-1">audit ×2</span>}
      </div>
      <CutLine scope={scope} />
      <dl className="space-y-1">
        <Row label="champion cut" value={scope.cut.toFixed(2)} />
        <Row label="shipped cut" value={scope.global_cut.toFixed(2)} />
        <Row label="certified cut" value={scope.certified_cut.toFixed(2)} />
        <Row label="audit labels" value={`${scope.audit_labels}${scope.holdout ? ` · ${scope.holdout} held out` : ""}`} />
        <Row label="error rate" value={scope.risk ? range(scope.risk) : "no labels yet"} />
        <Row label="support at cut" value={scope.probability_at_cut ? range(scope.probability_at_cut) : "needs 50 labels"} />
        <Row
          label="memory"
          value={
            scope.memory
              ? `${scope.memory.applies ? "served" : "shadow"} · ${scope.memory.wins} right · ${scope.memory.losses} wrong`
              : "shadow · no audited flips"
          }
        />
      </dl>
      {scope.display && <Display display={scope.display} name={name} />}
      <p className={cn("label-mono mt-2", latest ? "text-unsupported" : "text-faint")}>
        {latest ? `alarm ${timeAgo(latest.created_at)} · ${scope.alarms.length} total` : "no alarms"}
      </p>
    </li>
  );
}

interface Night {
  steps?: { name: string; status: string; detail: string }[];
  allocated_to?: string | null;
  routed?: { disagreements: number };
}

function Consolidation({ event }: { event: NonNullable<LearnStatus["consolidation"]> }) {
  const night = event.detail as Night;
  return (
    <div className="border-t border-line pt-3">
      <p className="label-mono text-fg">last consolidation · {timeAgo(event.created_at)}</p>
      <ul className="mt-2 space-y-1">
        {(night.steps ?? []).map((s) => (
          <li key={s.name} className="text-xs">
            <span className={cn("label-mono mr-2", s.status === "done" || s.status === "skipped" ? "text-faint" : "text-unsupported")}>
              {s.name.replace("_", " ")} · {s.status}
            </span>
            {s.detail}
          </li>
        ))}
      </ul>
    </div>
  );
}

export function LearnView({ status, names }: { status: LearnStatus; names: Map<string, string> }) {
  const label = (scope: string) => (scope === "deployment" ? "deployment" : (names.get(scope.replace("collection:", "")) ?? scope));
  return (
    <section aria-label="Calibration" className="brackets panel m-3 p-3">
      <SectionTitle>Calibration</SectionTitle>
      <ul>
        {status.scopes.map((s) => (
          <Scope key={s.scope} scope={s} name={label(s.scope)} />
        ))}
      </ul>
      {status.consolidation && <Consolidation event={status.consolidation} />}
    </section>
  );
}

export function LearnPanel() {
  const status = useLearnStatus();
  const collections = useCollections();
  if (!status.data?.consolidation && !status.data?.scopes?.some((s) => s.audit_labels > 0 || s.alarms.length > 0)) return null;
  return <LearnView status={status.data} names={new Map((collections.data ?? []).map((c) => [c.id, c.name]))} />;
}

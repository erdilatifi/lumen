import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Copy, Gauge } from "lucide-react";
import { useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import type { Connection, LimitView, UsageTotal } from "@/api/types";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { Input, Select } from "@/components/ui/input";
import { ErrorNote } from "@/components/ui/misc";
import { USAGE_CARD_TEXT } from "@/text/usage-card";
import { USAGE_CARD_WORDS } from "@/text/usage-card";

const usageKey = ["usage"] as const;

const usd = (amount: number) => `$${amount.toFixed(amount > 0 && amount < 0.01 ? 4 : 2)}`;

const known = (value: number | null | undefined) => (value == null ? "unknown" : value.toLocaleString("en-US"));

function withoutCost(calls: number) {
  return USAGE_CARD_WORDS.withoutAKnownCost(calls, calls === 1 ? "call" : "calls", calls === 1 ? "is" : "are");
}

function withoutTokens(calls: number) {
  return USAGE_CARD_WORDS.sentNoTokenCounts(calls, calls === 1 ? "call" : "calls", calls === 1 ? "its" : "their");
}

function Totals({ title, totals }: { title: string; totals: UsageTotal[] }) {
  return (
    <section aria-label={title}>
      <h3 className="label-mono">{title}</h3>
      {totals.length ? (
        <ul className="mt-1 divide-y divide-line border border-line">
          {totals.map((t) => (
            <li key={`${t.connection_id ?? ""}/${t.provider}/${t.model}`} className="flex flex-wrap justify-between gap-x-4 px-3 py-2">
              <span className="text-sm">{t.provider} · {t.model}</span>
              <span className="font-mono text-[0.6875rem] text-faint">
                {t.calls} {t.calls === 1 ? USAGE_CARD_TEXT.call : USAGE_CARD_TEXT.calls} · {USAGE_CARD_TEXT.tokens(String(known(t.input_tokens)), String(known(t.output_tokens)))} · {t.cost_usd == null ? USAGE_CARD_TEXT.costUnknown : usd(t.cost_usd)}
              </span>
              {t.estimated_usd > 0 && <span className="w-full text-xs text-muted">{USAGE_CARD_TEXT.estimate(usd(t.estimated_usd))}</span>}
              {t.calls_without_tokens > 0 && <span className="w-full text-xs text-muted">{withoutTokens(t.calls_without_tokens)}</span>}
              {t.calls_without_cost > 0 && <span className="w-full text-xs text-muted">{withoutCost(t.calls_without_cost)}</span>}
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-xs text-faint">{USAGE_CARD_TEXT.noModelWasAsked}</p>
      )}
    </section>
  );
}

function Limit({ connection, period, saved }: { connection: Connection; period: "day" | "month"; saved?: LimitView }) {
  const client = useQueryClient();
  const [amount, setAmount] = useState<string | null>(null);
  const [action, setAction] = useState<"stop" | "warn" | null>(null);
  const done = () => {
    setAmount(null);
    setAction(null);
    return client.invalidateQueries({ queryKey: usageKey });
  };
  const save = useMutation({
    mutationFn: (limit: { amount_usd: number; action: "stop" | "warn" }) => backend().setLimit(connection.id, period, limit),
    onSuccess: done,
  });
  const remove = useMutation({ mutationFn: () => backend().removeLimit(connection.id, period), onSuccess: done });
  const shownAmount = amount ?? (saved ? String(saved.amount_usd) : "");
  const shownAction = action ?? saved?.action ?? "stop";
  const parsed = Number(shownAmount);
  const changed = amount !== null || action !== null;
  const name = `${connection.label}, per ${period}`;
  return (
    <form
      className="flex flex-wrap items-center gap-2"
      onSubmit={(e: FormEvent) => {
        e.preventDefault();
        if (parsed > 0) save.mutate({ amount_usd: parsed, action: shownAction });
      }}
    >
      <span className="w-20 text-xs text-muted">{USAGE_CARD_TEXT.per(period)}</span>
      <Input type="number" min={0} step="any" className="w-24" placeholder={USAGE_CARD_TEXT.usd} aria-label={USAGE_CARD_TEXT.limitInUsd(name)} value={shownAmount} onChange={(e) => setAmount(e.target.value)} />
      <Select aria-label={USAGE_CARD_TEXT.whenReached(name)} value={shownAction} onChange={(e) => setAction(e.target.value as "stop" | "warn")}>
        <option value="stop">{USAGE_CARD_TEXT.stopAsking}</option>
        <option value="warn">{USAGE_CARD_TEXT.onlyWarn}</option>
      </Select>
      <Button type="submit" size="sm" aria-label={USAGE_CARD_TEXT.saveLimit(name)} disabled={!changed || !(parsed > 0) || save.isPending}>{USAGE_CARD_TEXT.save}</Button>
      {saved && (
        <Button type="button" size="sm" variant="ghost" aria-label={USAGE_CARD_TEXT.removeLimit(name)} onClick={() => remove.mutate()}>{USAGE_CARD_TEXT.remove}</Button>
      )}
      {saved && (
        <span className="font-mono text-[0.6875rem] text-faint">{USAGE_CARD_TEXT.spentOf(usd(saved.spent_usd), usd(saved.amount_usd))}</span>
      )}
      {saved?.reached && <Badge tone={saved.action === "stop" ? "unsupported" : "partial"}>{USAGE_CARD_TEXT.limitReached}</Badge>}
      {saved && saved.calls_without_cost > 0 && <span className="w-full text-xs text-muted">{withoutCost(saved.calls_without_cost)}</span>}
      <ErrorNote error={save.error ?? remove.error} />
    </form>
  );
}

function Summary() {
  const [copied, setCopied] = useState(false);
  const summary = useMutation({
    mutationFn: () => backend().usageSummary(),
    onSuccess: async ({ text }) => {
      setCopied(false);
      await navigator.clipboard?.writeText(text).then(() => setCopied(true), () => undefined);
    },
  });
  return (
    <div className="space-y-2">
      <Button type="button" variant="ghost" onClick={() => summary.mutate()} disabled={summary.isPending}>
        <Copy />{" "}{USAGE_CARD_TEXT.copyMyUsageSummary}
      </Button>
      <p className="text-xs text-muted" role="status">
        {copied ? USAGE_CARD_TEXT.copiedNothingWasSent : USAGE_CARD_TEXT.countsOnlyNothingFrom}
      </p>
      {summary.data && <pre className="select-all whitespace-pre-wrap border border-line p-2 font-mono text-[0.6875rem]">{summary.data.text}</pre>}
      <ErrorNote error={summary.error} />
    </div>
  );
}

export function UsageCard() {
  const usage = useQuery({ queryKey: usageKey, queryFn: () => backend().usage(), retry: false });
  const connections = useQuery({ queryKey: ["connections"], queryFn: () => backend().connections(), retry: false });
  return (
    <Card className="lg:col-span-2">
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Gauge className="size-4" />{" "}{USAGE_CARD_TEXT.costAndLimits}</CardTitle>
        <span className="text-xs text-faint">{USAGE_CARD_TEXT.estimatesFromThePrices}</span>
      </CardHeader>
      <CardBody className="space-y-4">
        {usage.data && (
          <>
            <Totals title={USAGE_CARD_TEXT.today} totals={usage.data.today} />
            <Totals title={USAGE_CARD_TEXT.thisMonth} totals={usage.data.month} />
            {connections.data?.map((connection) => (
              <fieldset key={connection.id} className="space-y-2">
                <legend className="text-sm font-medium">{USAGE_CARD_TEXT.limitsFor(connection.label)}</legend>
                {(["day", "month"] as const).map((period) => (
                  <Limit
                    key={period}
                    connection={connection}
                    period={period}
                    saved={usage.data.limits.find((l) => l.connection_id === connection.id && l.period === period)}
                  />
                ))}
              </fieldset>
            ))}
            <p className="text-xs text-muted">{USAGE_CARD_TEXT.aLimitStopsThe}</p>
          </>
        )}
        <ErrorNote error={usage.error ?? connections.error} />
        <Summary />
      </CardBody>
    </Card>
  );
}

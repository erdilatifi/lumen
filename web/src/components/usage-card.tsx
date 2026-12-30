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

const usageKey = ["usage"] as const;

const usd = (amount: number) => `$${amount.toFixed(amount > 0 && amount < 0.01 ? 4 : 2)}`;

const known = (value: number | null | undefined) => (value == null ? "unknown" : value.toLocaleString("en-US"));

function withoutCost(calls: number) {
  return `${calls} ${calls === 1 ? "call" : "calls"} without a known cost ${calls === 1 ? "is" : "are"} not counted`;
}

function withoutTokens(calls: number) {
  return `${calls} ${calls === 1 ? "call" : "calls"} sent no token counts, so ${calls === 1 ? "its" : "their"} tokens are estimates`;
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
                {t.calls} {t.calls === 1 ? "call" : "calls"} · in {known(t.input_tokens)} · out {known(t.output_tokens)} · {t.cost_usd == null ? "cost unknown" : usd(t.cost_usd)}
              </span>
              {t.estimated_usd > 0 && <span className="w-full text-xs text-muted">{usd(t.estimated_usd)} of this is an estimate</span>}
              {t.calls_without_tokens > 0 && <span className="w-full text-xs text-muted">{withoutTokens(t.calls_without_tokens)}</span>}
              {t.calls_without_cost > 0 && <span className="w-full text-xs text-muted">{withoutCost(t.calls_without_cost)}</span>}
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-xs text-faint">No model was asked.</p>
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
      <span className="w-20 text-xs text-muted">per {period}</span>
      <Input type="number" min={0} step="any" className="w-24" placeholder="USD" aria-label={`Limit in USD for ${name}`} value={shownAmount} onChange={(e) => setAmount(e.target.value)} />
      <Select aria-label={`When the limit is reached for ${name}`} value={shownAction} onChange={(e) => setAction(e.target.value as "stop" | "warn")}>
        <option value="stop">stop asking</option>
        <option value="warn">only warn</option>
      </Select>
      <Button type="submit" size="sm" aria-label={`Save limit for ${name}`} disabled={!changed || !(parsed > 0) || save.isPending}>Save</Button>
      {saved && (
        <Button type="button" size="sm" variant="ghost" aria-label={`Remove limit for ${name}`} onClick={() => remove.mutate()}>Remove</Button>
      )}
      {saved && (
        <span className="font-mono text-[0.6875rem] text-faint">{usd(saved.spent_usd)} of {usd(saved.amount_usd)}</span>
      )}
      {saved?.reached && <Badge tone={saved.action === "stop" ? "unsupported" : "partial"}>limit reached</Badge>}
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
        <Copy /> Copy my usage summary
      </Button>
      <p className="text-xs text-muted" role="status">
        {copied ? "Copied. Nothing was sent." : "Counts only, nothing from your documents. Nothing is sent: you paste it where you like."}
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
        <CardTitle className="flex items-center gap-2"><Gauge className="size-4" /> Cost and limits</CardTitle>
        <span className="text-xs text-faint">Estimates from the prices Lumen knows. The bill from the model's company is what counts.</span>
      </CardHeader>
      <CardBody className="space-y-4">
        {usage.data && (
          <>
            <Totals title="Today" totals={usage.data.today} />
            <Totals title="This month" totals={usage.data.month} />
            {connections.data?.map((connection) => (
              <fieldset key={connection.id} className="space-y-2">
                <legend className="text-sm font-medium">Limits for {connection.label}</legend>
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
            <p className="text-xs text-muted">A limit stops the next question, not the one being answered. Days and months start at midnight UTC. Questions sent through the Lumen proxy are counted, but no limit stops them.</p>
          </>
        )}
        <ErrorNote error={usage.error ?? connections.error} />
        <Summary />
      </CardBody>
    </Card>
  );
}

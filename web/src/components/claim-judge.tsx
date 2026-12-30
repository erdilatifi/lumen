import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Check, CircleHelp, Crosshair, X } from "lucide-react";
import { useState } from "react";
import { backend } from "@/api/backend-context";
import { keys, useClaimRefs } from "@/api/queries";
import type { JudgementReason, ReviewSpan } from "@/api/types";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Select } from "@/components/ui/input";
import { ErrorNote } from "@/components/ui/misc";
import { DISPUTE_REASONS, reasonLabel } from "@/lib/review-options";
import { cn } from "@/lib/utils";
import { SpanPicker } from "./span-picker";

interface JudgeSource {
  tag: string;
  text: string;
}

function WherePicker({
  sources,
  span,
  onChange,
}: {
  sources: JudgeSource[];
  span: ReviewSpan | null;
  onChange: (span: ReviewSpan | null) => void;
}) {
  const [tag, setTag] = useState(sources[0]?.tag ?? "");
  const source = sources.find((s) => s.tag === tag) ?? sources[0];
  if (!source) return null;
  const marks = span && span.source === source.tag ? [{ start: span.start, end: span.end }] : [];
  return (
    <div className="space-y-2">
      <Select aria-label="Source to mark" className="h-7 w-auto font-mono text-xs" value={source.tag} onChange={(e) => setTag(e.target.value)}>
        {sources.map((s) => (
          <option key={s.tag} value={s.tag}>
            {s.tag}
          </option>
        ))}
      </Select>
      <SpanPicker
        text={source.text}
        spans={marks}
        onPick={(p) => onChange({ source: source.tag, start: p.start, end: p.end })}
      />
      {span && (
        <p className="font-mono text-[0.6875rem] text-muted">
          Marked {span.source} · characters {span.start}–{span.end}{" "}
          <button type="button" className="underline" onClick={() => onChange(null)}>
            clear
          </button>
        </p>
      )}
    </div>
  );
}

export function ClaimJudge({ traceId, sentenceIndex, sources = [] }: { traceId: string; sentenceIndex: number; sources?: JudgeSource[] }) {
  const refs = useClaimRefs(traceId);
  const client = useQueryClient();
  const [disputing, setDisputing] = useState(false);
  const [reason, setReason] = useState<JudgementReason | null>(null);
  const [where, setWhere] = useState(false);
  const [span, setSpan] = useState<ReviewSpan | null>(null);
  const ref = refs.data?.find((r) => r.sentence_index === sentenceIndex);
  const send = useMutation({
    mutationFn: (body: { stance: "confirm" | "dispute"; reason?: JudgementReason; span?: ReviewSpan }) =>
      backend().judgeClaim(ref!.id, body),
    onSuccess: () => {
      setDisputing(false);
      return client.invalidateQueries({ queryKey: keys.claimRefs(traceId) });
    },
  });

  if (backend().mode !== "live") return null;
  if (!ref) return <span className="label-mono text-faint">saving claim…</span>;
  if (ref.stance) {
    const label = ref.stance === "confirm" ? "Confirmed" : `Disputed${reasonLabel(ref.reason) ? ` · ${reasonLabel(ref.reason)}` : ""}`;
    return (
      <div className="flex flex-wrap items-center gap-2 text-xs text-muted" data-testid="judged">
        <Badge>{label}</Badge>
        <span>Queued for blind review.</span>
      </div>
    );
  }
  return (
    <div className="space-y-2">
      <div className="flex flex-wrap items-center gap-1.5">
        <span className="label-mono mr-1">your call</span>
        <Button size="sm" variant="outline" disabled={send.isPending} onClick={() => send.mutate({ stance: "confirm" })}>
          <Check /> Confirm
        </Button>
        <Button size="sm" variant="outline" aria-expanded={disputing} onClick={() => setDisputing(!disputing)}>
          <X /> Dispute
        </Button>
      </div>
      {disputing && (
        <fieldset className="space-y-3 border-l border-line-strong pl-3">
          <legend className="label-mono mb-1.5">Why is it wrong?</legend>
          <div className="flex flex-wrap gap-1.5" role="radiogroup" aria-label="Reason">
            {DISPUTE_REASONS.map((r) => (
              <button
                key={r.value}
                type="button"
                role="radio"
                aria-checked={reason === r.value}
                title={r.hint}
                onClick={() => setReason(r.value)}
                className={cn(
                  "border px-2 py-1 text-xs transition-colors",
                  reason === r.value ? "border-fg bg-fg text-bg" : "border-line text-muted hover:border-line-strong hover:text-fg",
                )}
              >
                {r.label}
              </button>
            ))}
          </div>
          {sources.length > 0 && (
            <div className="space-y-2">
              <Button size="sm" variant="ghost" aria-expanded={where} onClick={() => setWhere(!where)}>
                <Crosshair /> Show me where
              </Button>
              {where && <WherePicker sources={sources} span={span} onChange={setSpan} />}
            </div>
          )}
          <div className="flex items-center gap-2">
            <Button
              size="sm"
              disabled={!reason || send.isPending}
              onClick={() => send.mutate({ stance: "dispute", reason: reason ?? undefined, span: span ?? undefined })}
            >
              Send dispute
            </Button>
            <span className="inline-flex items-center gap-1 text-[0.6875rem] text-faint">
              <CircleHelp className="size-3" /> A reviewer re-checks it without seeing your call.
            </span>
          </div>
        </fieldset>
      )}
      <ErrorNote error={send.error} />
    </div>
  );
}

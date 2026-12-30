import { Crosshair } from "lucide-react";
import { useState } from "react";
import type { EvidenceShown, ReviewItem, ReviewLabel, ReviewLabelBody, ReviewSpan } from "@/api/types";
import { Button } from "@/components/ui/button";
import { Select } from "@/components/ui/input";
import { EVIDENCE_ANSWERS, LABELS } from "@/lib/review-options";
import { cn } from "@/lib/utils";
import { SpanPicker } from "./span-picker";
import { REVIEW_CARD_TEXT } from "@/text/review-card";
import { REVIEW_CARD_WORDS } from "@/text/review-card";

function Choice<T extends string>({
  name,
  options,
  value,
  onChange,
}: {
  name: string;
  options: { value: T; label: string; hint?: string }[];
  value: T | null;
  onChange: (v: T) => void;
}) {
  return (
    <div className="flex flex-wrap gap-1.5" role="radiogroup" aria-label={name}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="radio"
          aria-checked={value === o.value}
          title={o.hint}
          onClick={() => onChange(o.value)}
          className={cn(
            "border px-3 py-1.5 text-sm transition-colors",
            value === o.value ? "border-fg bg-fg text-bg" : "border-line text-muted hover:border-line-strong hover:text-fg",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function ReviewCard({
  item,
  busy,
  onSubmit,
}: {
  item: ReviewItem;
  busy: boolean;
  onSubmit: (body: ReviewLabelBody) => void;
}) {
  const [startedAt] = useState(() => Date.now());
  const [label, setLabel] = useState<ReviewLabel | null>(null);
  const [evidence, setEvidence] = useState<EvidenceShown | null>(null);
  const [several, setSeveral] = useState(false);
  const [where, setWhere] = useState(false);
  const [span, setSpan] = useState<ReviewSpan | null>(null);
  const [tag, setTag] = useState(item.sources[0]?.id ?? "");
  const source = item.sources.find((s) => s.id === tag) ?? item.sources[0];
  const marks = span && source && span.source === source.id ? [{ start: span.start, end: span.end }] : [];

  return (
    <article className="space-y-6" aria-label={REVIEW_CARD_TEXT.claimToReview}>
      <div className="border-l border-fg pl-4">
        <p className="label-mono mb-1.5">{REVIEW_CARD_TEXT.claim}</p>
        <p className="text-[1.25rem] font-normal leading-7 tracking-tight">{item.claim}</p>
      </div>

      <section className="space-y-3" aria-label={REVIEW_CARD_TEXT.sources}>
        <div className="flex flex-wrap items-center gap-3">
          <p className="label-mono">{REVIEW_CARD_TEXT.sourceCount(item.sources.length)}</p>
          {item.sources.length > 1 && (
            <Select aria-label={REVIEW_CARD_TEXT.source} className="h-7 w-auto max-w-72 font-mono text-xs" value={source?.id ?? ""} onChange={(e) => setTag(e.target.value)}>
              {item.sources.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.id}
                  {s.title ? ` · ${s.title}` : ""}
                </option>
              ))}
            </Select>
          )}
          {item.sources.length === 1 && source?.title && <span className="font-mono text-xs text-muted">{source.title}</span>}
        </div>
        {source && (
          <SpanPicker
            text={source.text}
            spans={marks}
            radius={3000}
            onPick={where ? (p) => setSpan({ source: source.id, start: p.start, end: p.end }) : undefined}
          />
        )}
        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" variant="ghost" aria-expanded={where} onClick={() => setWhere(!where)}>
            <Crosshair />{" "}{REVIEW_CARD_TEXT.showMeWhere}
          </Button>
          {span && (
            <span className="font-mono text-[0.6875rem] text-muted">
              {REVIEW_CARD_TEXT.marked(span.source, span.start, span.end)}{" "}
              <button type="button" className="underline" onClick={() => setSpan(null)}>
                {REVIEW_CARD_TEXT.clear}
              </button>
            </span>
          )}
        </div>
      </section>

      <section className="space-y-2" aria-label={REVIEW_CARD_TEXT.yourLabel}>
        <p className="label-mono">{REVIEW_CARD_TEXT.doTheSourcesSupport}</p>
        <Choice name="Label" options={LABELS} value={label} onChange={setLabel} />
      </section>

      <section className="space-y-2" aria-label={REVIEW_CARD_TEXT.evidenceShown}>
        <p className="label-mono">{REVIEW_CARD_TEXT.wasTheEvidenceAmong}</p>
        <Choice name={REVIEW_CARD_WORDS.evidenceShown} options={EVIDENCE_ANSWERS} value={evidence} onChange={setEvidence} />
      </section>

      <label className="flex items-center gap-2 text-sm text-muted">
        <input type="checkbox" checked={several} onChange={(e) => setSeveral(e.target.checked)} />
        {REVIEW_CARD_TEXT.thisSentenceHoldsSeveral}
      </label>

      <Button
        disabled={!label || !evidence || busy}
        onClick={() =>
          label &&
          evidence &&
          onSubmit({
            label,
            evidence_shown: evidence,
            several_claims: several,
            span: span ?? undefined,
            seconds: Math.round(((Date.now() - startedAt) / 1000) * 10) / 10,
          })
        }
      >
        {REVIEW_CARD_TEXT.saveLabel}
      </Button>
    </article>
  );
}

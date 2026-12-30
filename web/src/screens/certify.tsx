import { useQuery } from "@tanstack/react-query";
import { useNavigate, useSearch } from "@tanstack/react-router";
import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import type { Assignment, Labels } from "@/api/types";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Empty, ErrorNote, Kbd, ScreenHeader, SectionTitle, Skeleton, Stat } from "@/components/ui/misc";
import { firstOpen } from "@/lib/certify";
import { cn } from "@/lib/utils";
import { CERTIFY_TEXT } from "@/text/certify";
import { CERTIFY_WORDS } from "@/text/certify";

const REVIEWER = /^[a-z0-9-]{1,32}$/;

const KEYS: [string, string][] = [
  ["j / k", "next / previous sentence"],
  ["f", CERTIFY_WORDS.flagOrUnflagThe],
  ["n / Enter", CERTIFY_WORDS.saveAndGoTo],
  ["p", CERTIFY_WORDS.goBackOneItem],
  ["?", CERTIFY_WORDS.showOrHideThe],
];

function saved(labels: Labels, id: string | undefined): number[] {
  return id ? [...(labels.items[id]?.flagged ?? [])] : [];
}

export function Labeller({ assignment, save }: { assignment: Assignment; save: (labels: Labels) => Promise<void> }) {
  const { items } = assignment;
  const [labels, setLabels] = useState<Labels>(assignment.labels);
  const [index, setIndex] = useState(() => firstOpen(assignment));
  const [cursor, setCursor] = useState(0);
  const [flagged, setFlagged] = useState<number[]>(() => saved(assignment.labels, items[firstOpen(assignment)]?.id));
  const [help, setHelp] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const [saving, setSaving] = useState(false);
  const shownAt = useRef(0);
  const item = items[index];

  useEffect(() => {
    shownAt.current = performance.now();
  }, []);

  const go = useCallback(
    (to: number, from: Labels) => {
      const target = Math.max(0, Math.min(items.length, to));
      setIndex(target);
      setCursor(0);
      setFlagged(saved(from, items[target]?.id));
      shownAt.current = performance.now();
    },
    [items],
  );

  const next = useCallback(async () => {
    if (!item || saving) return;
    const spent = (performance.now() - shownAt.current) / 1000;
    const before = labels.items[item.id]?.seconds ?? 0;
    const updated: Labels = {
      ...labels,
      items: { ...labels.items, [item.id]: { flagged: [...flagged].sort((a, b) => a - b), seconds: Math.round((before + spent) * 10) / 10 } },
    };
    setSaving(true);
    try {
      await save(updated);
      setLabels(updated);
      setError(null);
      go(index + 1, updated);
    } catch (e) {
      setError(e);
    } finally {
      setSaving(false);
    }
  }, [item, saving, labels, flagged, save, go, index]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.target instanceof HTMLElement && e.target.closest("input, textarea, select")) return;
      const last = (item?.sentences.length ?? 1) - 1;
      const act: Record<string, () => void> = {
        j: () => setCursor((c) => Math.min(last, c + 1)),
        k: () => setCursor((c) => Math.max(0, c - 1)),
        f: () => setFlagged((f) => (f.includes(cursor) ? f.filter((s) => s !== cursor) : [...f, cursor])),
        n: () => void next(),
        Enter: () => void next(),
        p: () => go(index - 1, labels),
        "?": () => setHelp((h) => !h),
      };
      const run = act[e.key];
      if (!run) return;
      e.preventDefault();
      run();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [item, cursor, next, go, index, labels]);

  const done = Object.keys(labels.items).length;
  const pace = useMemo(() => {
    const seconds = Object.values(labels.items).reduce((sum, l) => sum + l.seconds, 0);
    return done ? seconds / done : null;
  }, [labels, done]);

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap gap-x-10 gap-y-3" aria-label={CERTIFY_TEXT.progress}>
        <Stat label={CERTIFY_TEXT.done} value={<span data-testid="done">{done}</span>} />
        <Stat label={CERTIFY_TEXT.left} value={<span data-testid="left">{items.length - done}</span>} />
        <Stat label={CERTIFY_TEXT.secondsPerItem} value={pace == null ? "–" : pace.toFixed(1)} />
        <Stat label={CERTIFY_TEXT.item} value={`${Math.min(index + 1, items.length)} / ${items.length}`} />
      </div>
      <ErrorNote error={error} />
      {help ? (
        <dl className="grid max-w-md grid-cols-[auto_1fr] gap-x-6 gap-y-1 border border-line p-3 text-sm" aria-label={CERTIFY_TEXT.keys}>
          {KEYS.map(([key, what]) => (
            <div key={key} className="contents">
              <dt><Kbd>{key}</Kbd></dt>
              <dd className="text-muted">{what}</dd>
            </div>
          ))}
        </dl>
      ) : (
        <p className="font-mono text-[0.6875rem] text-faint">{CERTIFY_TEXT.press}{" "}<Kbd>?</Kbd>{" "}{CERTIFY_TEXT.forTheKeys}</p>
      )}
      {item ? (
        <article className="grid gap-6 lg:grid-cols-[1fr_1fr]" aria-label={CERTIFY_TEXT.itemNumber(index + 1)}>
          <section>
            <SectionTitle>{CERTIFY_TEXT.question}</SectionTitle>
            <p className="mb-6 text-[0.9375rem]">{item.question || "–"}</p>
            <SectionTitle>{CERTIFY_TEXT.answerSentences}</SectionTitle>
            <ol className="space-y-1">
              {item.sentences.map((sentence, i) => {
                const on = flagged.includes(i);
                return (
                  <li
                    key={i}
                    aria-current={i === cursor ? "true" : undefined}
                    data-flagged={on || undefined}
                    onClick={() => setCursor(i)}
                    className={cn(
                      "flex cursor-pointer gap-3 border px-3 py-2 text-sm",
                      i === cursor ? "border-fg" : "border-transparent",
                      on && "bg-fg text-bg",
                    )}
                  >
                    <span className="readout w-6 shrink-0 text-right text-[0.75rem] opacity-60">{i + 1}</span>
                    <span>{sentence}</span>
                    {on ? <span className="label-mono ml-auto shrink-0">{CERTIFY_TEXT.flagged}</span> : null}
                  </li>
                );
              })}
            </ol>
            <div className="mt-4 flex gap-2">
              <Button variant="outline" onClick={() => go(index - 1, labels)} disabled={index === 0}>{CERTIFY_TEXT.back}</Button>
              <Button onClick={() => void next()} disabled={saving}>{CERTIFY_TEXT.saveAndNext}</Button>
            </div>
          </section>
          <section>
            <SectionTitle>{CERTIFY_TEXT.passages}</SectionTitle>
            <div className="max-h-[60vh] space-y-3 overflow-auto pr-2">
              {item.passages.map((passage, i) => (
                <p key={i} className="border-l border-line-strong pl-3 text-[0.8125rem] leading-6 text-muted">
                  <span className="readout mr-2 text-[0.6875rem] text-faint">[{i + 1}]</span>
                  {passage}
                </p>
              ))}
            </div>
          </section>
        </article>
      ) : (
        <Empty title={CERTIFY_TEXT.everyItemIsLabelled}>
          {CERTIFY_TEXT.yourLabelsAreSaved}{" "}<code>lumen certify status</code>{" "}{CERTIFY_TEXT.toSeeBothReviewers}
        </Empty>
      )}
    </div>
  );
}

function ReviewerForm() {
  const navigate = useNavigate();
  const [name, setName] = useState("");
  const valid = REVIEWER.test(name);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (valid) void navigate({ to: "/certify", search: { reviewer: name } });
  };
  return (
    <form onSubmit={submit} className="flex max-w-md items-end gap-2">
      <label className="flex-1 space-y-1">
        <span className="label-mono">{CERTIFY_TEXT.reviewerName}</span>
        <Input value={name} onChange={(e) => setName(e.target.value.trim())} placeholder={CERTIFY_TEXT.lowercaseLettersDigitsDashes} autoFocus />
      </label>
      <Button type="submit" disabled={!valid}>{CERTIFY_TEXT.start}</Button>
    </form>
  );
}

export default function CertifyScreen() {
  const { reviewer } = useSearch({ from: "/certify" });
  const query = useQuery({
    queryKey: ["certify", reviewer],
    queryFn: () => backend().certifyItems(reviewer as string),
    enabled: !!reviewer,
    staleTime: Infinity,
    refetchOnWindowFocus: false,
  });
  return (
    <div className="space-y-6 p-6 lg:p-8">
      <ScreenHeader
        index="07"
        title={CERTIFY_TEXT.certify}
        caption={CERTIFY_TEXT.flagEveryAnswerSentence}
      >
        {reviewer ? <Stat label={CERTIFY_TEXT.reviewer} value={reviewer} /> : null}
      </ScreenHeader>
      {!reviewer ? (
        <ReviewerForm />
      ) : query.isPending ? (
        <Skeleton className="h-72" />
      ) : query.error ? (
        <ErrorNote error={query.error} />
      ) : (
        <Labeller assignment={query.data} save={(labels) => backend().saveLabels(labels)} />
      )}
    </div>
  );
}

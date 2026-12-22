import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { backend } from "@/api/backend-context";
import type { ShareItem } from "@/api/types";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ErrorNote } from "@/components/ui/misc";

const states = { not_shared: "Not shared", shared: "Consented", stale: "Changed since consent" } as const;

export function ShareCard({
  item,
  agreed,
  busy,
  onConsent,
  onWithdraw,
}: {
  item: ShareItem;
  agreed: boolean;
  busy: boolean;
  onConsent: (hash: string, redact: string[]) => Promise<unknown>;
  onWithdraw: () => void;
}) {
  const [draft, setDraft] = useState<ShareItem | null>(null);
  const shown = draft ?? item;
  const [term, setTerm] = useState("");
  const preview = useMutation({
    mutationFn: (redact: string[]) => backend().sharePreview(item.claim_id, { redact }),
    onSuccess: setDraft,
  });
  const locked = busy || preview.isPending;
  const redact = (value: string) => {
    const next = value.trim();
    if (next.length < 2 || shown.redact.includes(next)) return;
    preview.mutate([...shown.redact, next]);
    setTerm("");
  };
  const share = () => {
    const terms = shown.redact;
    onConsent(shown.content_hash, terms).then(
      () => setDraft(null),
      () => preview.mutate(terms),
    );
  };
  const withdraw = () => {
    setDraft(null);
    onWithdraw();
  };
  const found = Object.entries(shown.found);
  const rulesOnly = !shown.redactor.includes("+");
  return (
    <article className="space-y-3 border border-line p-4" aria-label={`Claim ${item.claim_id.slice(0, 8)}`}>
      <div className="flex flex-wrap items-center gap-2">
        <Badge>{states[shown.state]}</Badge>
        <Badge>{shown.label}</Badge>
        {shown.waiting_for > 0 && <Badge>waiting for {shown.waiting_for} other reviewer(s)</Badge>}
      </div>
      <p className="text-base">{shown.claim}</p>
      {shown.evidence.map((quote, i) => (
        <blockquote key={i} className="border-l-2 border-line pl-3 text-sm text-muted">
          {quote}
        </blockquote>
      ))}
      <dl className="flex flex-wrap gap-x-4 gap-y-1 font-mono text-xs text-muted">
        <div>model {shown.model}</div>
        <div>reviewers {shown.reliability}</div>
        <div>redactor {shown.redactor}</div>
        <div>{found.length === 0 ? "no automatic redactions" : found.map(([kind, n]) => `${kind} ${n}`).join(", ")}</div>
      </dl>
      {rulesOnly && !shown.blocked && (
        <p className="border border-line p-3 text-sm">
          Redacted by rules only, without a name model. Names of people may be missed. Read the text and redact any that remain before you share it.
        </p>
      )}
      {shown.blocked ? (
        <p className="text-sm">This claim cannot be shared: {shown.blocked}.</p>
      ) : (
        <>
          {shown.possible_names.length > 0 && (
            <div className="flex flex-wrap items-center gap-2 text-sm">
              <span className="text-muted">Possible names. Click to redact:</span>
              <Button size="sm" variant="outline" onClick={() => preview.mutate([...new Set([...shown.redact, ...shown.possible_names])])} disabled={locked}>
                Redact all
              </Button>
              {shown.possible_names.map((name) => (
                <Button key={name} size="sm" variant="outline" onClick={() => redact(name)} disabled={locked}>
                  {name}
                </Button>
              ))}
            </div>
          )}
          <form
            className="flex flex-wrap gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              redact(term);
            }}
          >
            <input
              aria-label="Text to redact"
              placeholder="Other text to redact"
              value={term}
              onChange={(e) => setTerm(e.target.value)}
              className="h-9 min-w-0 flex-1 border border-line bg-transparent px-3 text-sm"
            />
            <Button type="submit" variant="outline" disabled={locked || term.trim().length < 2}>
              Redact
            </Button>
          </form>
          {shown.redact.length > 0 && (
            <div className="flex flex-wrap items-center gap-2 text-sm">
              <span className="text-muted">Redacting:</span>
              {shown.redact.map((t) => (
                <Button key={t} size="sm" variant="ghost" aria-label={`Stop redacting ${t}`} disabled={locked} onClick={() => preview.mutate(shown.redact.filter((r) => r !== t))}>
                  {t} ×
                </Button>
              ))}
            </div>
          )}
        </>
      )}
      <div className="flex flex-wrap gap-2">
        {!shown.blocked && (
          <Button onClick={share} disabled={!agreed || locked || shown.state === "shared"}>
            Share this claim
          </Button>
        )}
        {item.state !== "not_shared" && (
          <Button variant="outline" onClick={withdraw} disabled={locked}>
            Withdraw consent
          </Button>
        )}
      </div>
      <ErrorNote error={preview.error} />
    </article>
  );
}

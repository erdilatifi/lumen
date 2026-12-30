import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Share2 } from "lucide-react";
import { useState } from "react";
import { backend } from "@/api/backend-context";
import { keys, useShareClaims } from "@/api/queries";
import type { ShareLicence } from "@/api/types";
import { ShareCard } from "@/components/share-card";
import { Empty, ErrorNote, ScreenHeader, Skeleton, Stat } from "@/components/ui/misc";
import { SHARE } from "@/text/share";

export function Licence({ licence, agreed, onAgree }: { licence: ShareLicence; agreed: boolean; onAgree: (v: boolean) => void }) {
  return (
    <div className="space-y-3 border border-line p-4">
      <details>
        <summary className="cursor-pointer font-mono text-xs uppercase tracking-wider">{SHARE.agreement(licence.id)}</summary>
        <div className="mt-3 max-h-72 overflow-y-auto whitespace-pre-wrap text-sm leading-relaxed text-muted" tabIndex={0}>
          {licence.text}
        </div>
      </details>
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={agreed} onChange={(e) => onAgree(e.target.checked)} />
        {SHARE.grant(licence.id)}
      </label>
    </div>
  );
}

export default function ShareScreen() {
  const live = backend().mode === "live";
  const list = useShareClaims(live);
  const client = useQueryClient();
  const [agreed, setAgreed] = useState(false);
  const refresh = () => client.invalidateQueries({ queryKey: keys.shareClaims });
  const consent = useMutation({
    mutationFn: ({ claim, hash, redact }: { claim: string; hash: string; redact: string[] }) =>
      backend().shareConsent(claim, { licence: list.data!.licence.id, content_hash: hash, redact }),
    onSettled: refresh,
  });
  const withdraw = useMutation({
    mutationFn: (claim: string) => backend().shareWithdraw(claim),
    onSettled: refresh,
  });
  const data = list.data;
  const shared = data?.claims.filter((c) => c.state === "shared").length ?? 0;
  return (
    <div className="mx-auto max-w-[1100px] space-y-6 px-6 py-6">
      <ScreenHeader
        index="09"
        title={SHARE.title}
        caption={SHARE.caption}
      >
        {data && (
          <>
            <Stat label={SHARE.reviewed} value={data.claims.length} hint={SHARE.trustedClaims} />
            <Stat label={SHARE.consented} value={shared} hint={SHARE.byYou} />
            <Stat label={SHARE.waiting} value={data.awaiting_trust} hint={SHARE.noTrustedLabel} />
          </>
        )}
      </ScreenHeader>
      {!live ? (
        <Empty icon={<Share2 />} title={SHARE.liveOnly} />
      ) : list.isLoading ? (
        <Skeleton className="h-72" />
      ) : list.error ? (
        <ErrorNote error={list.error} />
      ) : !data ? null : (
        <>
          <Licence licence={data.licence} agreed={agreed} onAgree={setAgreed} />
          {data.pending_withdrawals > 0 && (
            <p className="border border-line p-3 text-sm">
              {SHARE.awaitWithdrawal(data.pending_withdrawals)} <code>lumen share withdrawals --out FILE</code>.
            </p>
          )}
          {data.claims.length === 0 ? (
            <Empty icon={<Share2 />} title={SHARE.nothing}>
              {SHARE.onlyTrusted}
              {data.awaiting_trust > 0 && ` ${SHARE.stillWaiting(data.awaiting_trust)}`}
            </Empty>
          ) : (
            <ul className="space-y-4">
              {data.claims.map((claim) => (
                <li key={claim.claim_id}>
                  <ShareCard
                    item={claim}
                    agreed={agreed}
                    busy={consent.isPending || withdraw.isPending}
                    onConsent={(hash, redact) => consent.mutateAsync({ claim: claim.claim_id, hash, redact })}
                    onWithdraw={() => withdraw.mutate(claim.claim_id)}
                  />
                </li>
              ))}
            </ul>
          )}
          <ErrorNote error={consent.error ?? withdraw.error} />
          <p className="text-sm text-muted">
            {SHARE.owner} <code>lumen share preview</code> {SHARE.and} <code>lumen share package</code>.
          </p>
        </>
      )}
    </div>
  );
}

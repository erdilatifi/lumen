import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Share2 } from "lucide-react";
import { useState } from "react";
import { backend } from "@/api/backend-context";
import { keys, useShareClaims } from "@/api/queries";
import type { ShareLicence } from "@/api/types";
import { ShareCard } from "@/components/share-card";
import { Empty, ErrorNote, ScreenHeader, Skeleton, Stat } from "@/components/ui/misc";

export function Licence({ licence, agreed, onAgree }: { licence: ShareLicence; agreed: boolean; onAgree: (v: boolean) => void }) {
  return (
    <div className="space-y-3 border border-line p-4">
      <details>
        <summary className="cursor-pointer font-mono text-xs uppercase tracking-wider">Contributor data agreement · {licence.id}</summary>
        <div className="mt-3 max-h-72 overflow-y-auto whitespace-pre-wrap text-sm leading-relaxed text-muted" tabIndex={0}>
          {licence.text}
        </div>
      </details>
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={agreed} onChange={(e) => onAgree(e.target.checked)} />
        I have read {licence.id} and grant it for the claims I share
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
        index="08"
        title="Share"
        caption="Nothing is shared unless you consent to that claim. Consent writes to this machine only; nothing is sent."
      >
        {data && (
          <>
            <Stat label="Reviewed" value={data.claims.length} hint="trusted claims" />
            <Stat label="Consented" value={shared} hint="by you" />
            <Stat label="Waiting" value={data.awaiting_trust} hint="no trusted label yet" />
          </>
        )}
      </ScreenHeader>
      {!live ? (
        <Empty icon={<Share2 />} title="Sharing runs on a live server" />
      ) : list.isLoading ? (
        <Skeleton className="h-72" />
      ) : list.error ? (
        <ErrorNote error={list.error} />
      ) : !data ? null : (
        <>
          <Licence licence={data.licence} agreed={agreed} onAgree={setAgreed} />
          {data.pending_withdrawals > 0 && (
            <p className="border border-line p-3 text-sm">
              {data.pending_withdrawals} packaged record(s) await withdrawal. Run <code>lumen share withdrawals --out FILE</code>.
            </p>
          )}
          {data.claims.length === 0 ? (
            <Empty icon={<Share2 />} title="Nothing to share">
              Only claims with a trusted label can be shared, so that unreliable labels never reach the shared set. A label becomes trusted once your
              reliability is measured on enough planted controls, or a second reviewer agrees.
              {data.awaiting_trust > 0 && ` ${data.awaiting_trust} claim(s) you reviewed are still waiting for that.`}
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
            The owner packages consented claims with <code>lumen share preview</code> and <code>lumen share package</code>.
          </p>
        </>
      )}
    </div>
  );
}

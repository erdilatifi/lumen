import { CircleAlert, CircleCheck, CircleDashed, CircleHelp } from "lucide-react";
import type { Verdict } from "@/api/types";
import { Badge, type Tone } from "@/components/ui/badge";
import { VERDICT_TEXT } from "@/text/verdict";
import { VERDICT_WORDS } from "@/text/verdict";

const verdictTone: Record<Verdict, Tone> = { supported: "supported", partial: "partial", unsupported: "unsupported" };

const verdictLabel: Record<Verdict, string> = {
  supported: "Supported",
  partial: VERDICT_WORDS.partlySupported,
  unsupported: "Unsupported",
};

export function VerdictIcon({ verdict, className }: { verdict?: Verdict | null; className?: string }) {
  if (verdict === "supported") return <CircleCheck role="img" aria-label={VERDICT_TEXT.supported} className={className} />;
  if (verdict === "partial") return <CircleHelp role="img" aria-label={VERDICT_TEXT.partlySupported} className={className} />;
  if (verdict === "unsupported") return <CircleAlert role="img" aria-label={VERDICT_TEXT.unsupported} className={className} />;
  return <CircleDashed role="img" aria-label={VERDICT_TEXT.checking} className={className} />;
}

export function VerdictBadge({ verdict, score }: { verdict: Verdict; score?: number }) {
  return (
    <Badge tone={verdictTone[verdict]}>
      <VerdictIcon verdict={verdict} />
      {verdictLabel[verdict]}
      {score != null ? <span className="opacity-70">{score.toFixed(2)}</span> : null}
    </Badge>
  );
}

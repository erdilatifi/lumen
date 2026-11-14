import { CircleAlert, CircleCheck, CircleDashed, CircleHelp } from "lucide-react";
import type { Verdict } from "@/api/types";
import { Badge, type Tone } from "@/components/ui/badge";

export const verdictTone: Record<Verdict, Tone> = { supported: "supported", partial: "partial", unsupported: "unsupported" };

const verdictLabel: Record<Verdict, string> = {
  supported: "Supported",
  partial: "Partly supported",
  unsupported: "Unsupported",
};

export function VerdictIcon({ verdict, className }: { verdict?: Verdict | null; className?: string }) {
  if (verdict === "supported") return <CircleCheck aria-label="supported" className={className} />;
  if (verdict === "partial") return <CircleHelp aria-label="partly supported" className={className} />;
  if (verdict === "unsupported") return <CircleAlert aria-label="unsupported" className={className} />;
  return <CircleDashed aria-label="checking" className={className} />;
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

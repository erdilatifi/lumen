import { CircleSlash, History, RefreshCw } from "lucide-react";
import type { SentenceState, Verdict } from "@/api/types";
import { Badge } from "@/components/ui/badge";
import { VerdictBadge } from "@/components/verdict";
import { STATE_LABEL } from "@/lib/standing";

export function StateIcon({ state, className }: { state: Exclude<SentenceState, "live">; className?: string }) {
  const Icon = { dirty: RefreshCw, withdrawn: CircleSlash, unknown: History }[state];
  return <Icon role="img" aria-label={STATE_LABEL[state].toLowerCase()} className={className} />;
}

export function SentenceBadge({ verdict, score, state }: { verdict: Verdict; score?: number; state?: SentenceState }) {
  if (state === "dirty" || state === "withdrawn")
    return (
      <Badge tone={state === "dirty" ? "partial" : "unsupported"}>
        <StateIcon state={state} />
        {STATE_LABEL[state]}
      </Badge>
    );
  if (state === "unknown" && verdict === "supported")
    return (
      <Badge>
        <History aria-hidden />
        {STATE_LABEL.unknown}
      </Badge>
    );
  return <VerdictBadge verdict={verdict} score={score} />;
}

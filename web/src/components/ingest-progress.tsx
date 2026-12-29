import { useJobs } from "@/api/queries";
import { Badge } from "@/components/ui/badge";
import { jobSummary } from "@/lib/upload";
import { timeAgo } from "@/lib/utils";
import { useApp } from "@/state/app";

export function IngestProgress({ empty }: { empty: string }) {
  const jobs = useJobs(true);
  const developerTools = useApp((s) => s.developerTools);
  const recent = (jobs.data ?? []).filter((j) => j.kind === "ingest").slice(0, 6);
  return recent.length === 0 ? (
    <p className="text-sm text-faint">{empty}</p>
  ) : (
    <ul className="space-y-2">
      {recent.map((j) => (
        <li key={j.id} className="panel p-3 text-xs">
          <div className="flex items-center gap-2">
            <Badge tone={j.status === "succeeded" ? "supported" : j.status === "failed" || j.status === "interrupted" ? "unsupported" : "dense"}>{j.status}</Badge>
            <span className="truncate text-muted" title={developerTools ? (j.message ?? undefined) : jobSummary(j.message, false)}>{jobSummary(j.message, developerTools)}</span>
            <span className="ml-auto font-mono text-faint">{timeAgo(j.updated_at)}</span>
          </div>
          <div className="segments mt-2 h-1 overflow-hidden bg-raised">
            <div className="h-full bg-dense transition-[width]" style={{ width: `${j.progress * 100}%` }} />
          </div>
        </li>
      ))}
    </ul>
  );
}

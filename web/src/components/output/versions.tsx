import { useState } from "react";
import { useComparison, useOutputVersions, useRestoreVersion } from "@/api/outputs";
import { Button } from "@/components/ui/button";
import { ErrorNote, Skeleton } from "@/components/ui/misc";
import { madeBy } from "@/lib/output";
import { timeAgo } from "@/lib/utils";
import { Diff } from "./diff";

export function Versions({ id, current, readOnly }: { id: string; current: string; readOnly?: boolean }) {
  const versions = useOutputVersions(id, true);
  const restore = useRestoreVersion(id);
  const [compared, setCompared] = useState<string>();
  const comparison = useComparison(id, compared, current);
  if (versions.isPending) return <Skeleton className="h-24" />;
  return (
    <div className="space-y-3">
      <ErrorNote error={versions.error ?? restore.error ?? comparison.error} />
      <ol aria-label="Versions" reversed className="border-t border-line">
        {[...(versions.data ?? [])].reverse().map((v) => (
          <li key={v.id} className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-line py-2 text-sm">
            <span className="min-w-0 flex-1">
              Version {v.number}, by {madeBy(v)} <span className="text-xs text-muted">{timeAgo(v.created_at)}</span>
            </span>
            {v.id === current ? (
              <span className="text-xs text-muted">Newest</span>
            ) : (
              <span className="flex">
                <Button size="sm" variant="ghost" aria-expanded={compared === v.id} aria-label={`Compare version ${v.number} with the newest`} onClick={() => setCompared(compared === v.id ? undefined : v.id)}>Compare</Button>
                {!readOnly && <Button size="sm" variant="ghost" aria-label={`Restore version ${v.number}`} disabled={restore.isPending} onClick={() => restore.mutate(v.id)}>Restore</Button>}
              </span>
            )}
          </li>
        ))}
      </ol>
      {compared && (comparison.data ? <Diff lines={comparison.data.lines} /> : comparison.isPending && <Skeleton className="h-16" />)}
    </div>
  );
}

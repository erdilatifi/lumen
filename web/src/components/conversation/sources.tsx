import { useMemo } from "react";
import { useTrace } from "@/api/queries";
import { ErrorNote, Skeleton } from "@/components/ui/misc";
import { SourceCard } from "@/screens/ask";

export function MessageSources({ trace, active, onPick }: { trace: string; active: string | null; onPick: (tag: string | null) => void }) {
  const { data, isLoading, error } = useTrace(trace);
  const hits = useMemo(() => new Map((data?.hits ?? []).map((h) => [h.chunk.id, h])), [data]);
  if (isLoading) return <Skeleton className="h-24" />;
  if (error) return <ErrorNote error={error} />;
  if (!data?.sources.length) return <p className="text-xs text-faint">No sources were used.</p>;
  return (
    <ul aria-label="Sources" className="grid gap-3 sm:grid-cols-2">
      {data.sources.map((s) => (
        <SourceCard
          key={s.tag}
          source={s}
          hit={s.chunk_ids.map((id) => hits.get(id)).find(Boolean)}
          evidence={data.claims.flatMap((c) => c.evidence.filter((e) => e.source_tag === s.tag).map((e) => e.text))}
          active={active === s.tag}
          focused={false}
          onSelect={() => onPick(active === s.tag ? null : s.tag)}
          onCopy={() => {}}
        />
      ))}
    </ul>
  );
}

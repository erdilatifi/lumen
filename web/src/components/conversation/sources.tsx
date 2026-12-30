import { useMemo } from "react";
import { useTrace } from "@/api/queries";
import type { FileOrigin } from "@/api/types";
import { ErrorNote, Skeleton } from "@/components/ui/misc";
import { originWords } from "@/lib/chat";
import { SourceCard } from "@/screens/ask";
import { MESSAGE_SOURCES } from "@/text/chat-extras";

export function MessageSources({ trace, origins = [], active, onPick }: { trace: string; origins?: FileOrigin[]; active: string | null; onPick: (tag: string | null) => void }) {
  const { data, isLoading, error } = useTrace(trace);
  const hits = useMemo(() => new Map((data?.hits ?? []).map((h) => [h.chunk.id, h])), [data]);
  if (isLoading) return <Skeleton className="h-24" />;
  if (error) return <ErrorNote error={error} />;
  if (!data?.sources.length) return <p className="text-xs text-faint">{MESSAGE_SOURCES.none}</p>;
  const words = new Map(origins.map((o) => [o.document_id, originWords(o)]));
  return (
    <ul aria-label={MESSAGE_SOURCES.list} className="grid gap-3 sm:grid-cols-2">
      {data.sources.map((s) => (
        <SourceCard
          key={s.tag}
          source={s}
          hit={s.chunk_ids.map((id) => hits.get(id)).find(Boolean)}
          origin={words.get(s.document_id)}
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

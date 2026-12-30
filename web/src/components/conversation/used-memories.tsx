import { useState } from "react";
import { useFacts, useProjects } from "@/api/queries";
import type { Fact } from "@/api/types";
import { FactRow, ForgetDialog } from "@/components/fact-row";
import { Button } from "@/components/ui/button";
import { ErrorNote, Skeleton } from "@/components/ui/misc";
import { USED_MEMORIES } from "@/text/chat-extras";

function Used({ ids }: { ids: string[] }) {
  const facts = useFacts();
  const projects = useProjects();
  const [forgetting, setForgetting] = useState<Fact | null>(null);
  if (facts.isPending) return <Skeleton className="h-16" />;
  if (!facts.data) return <ErrorNote error={facts.error} />;
  const kept = facts.data.filter((f) => ids.includes(f.id));
  const gone = ids.length - kept.length;
  return (
    <>
      <ul aria-label={USED_MEMORIES.list} className="border-t border-line">
        {kept.map((fact) => (
          <FactRow key={fact.id} fact={fact} projects={projects.data ?? []} onForget={() => setForgetting(fact)} onDone={() => {}} />
        ))}
      </ul>
      {gone > 0 && <p className="text-xs text-muted">{USED_MEMORIES.gone(gone)}</p>}
      {forgetting && <ForgetDialog fact={forgetting} onClose={() => setForgetting(null)} onForgotten={() => setForgetting(null)} onClosed={() => {}} />}
    </>
  );
}

export function UsedMemories({ ids }: { ids: string[] }) {
  const [open, setOpen] = useState(false);
  if (!ids.length) return null;
  return (
    <div className="space-y-2">
      <Button size="sm" variant="ghost" className="-ml-2.5" aria-expanded={open} onClick={() => setOpen(!open)}>
        {USED_MEMORIES.used(ids.length)}
      </Button>
      {open && <Used ids={ids} />}
    </div>
  );
}

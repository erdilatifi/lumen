import { useState } from "react";
import { useOutputs } from "@/api/outputs";
import { Button } from "@/components/ui/button";
import { ErrorNote, SectionTitle } from "@/components/ui/misc";
import { Sheet } from "@/components/ui/sheet";
import { KIND_LABEL } from "@/lib/output";
import { timeAgo } from "@/lib/utils";
import { OutputPanel } from "./panel";

export function ResultsList({ project, readOnly }: { project: string; readOnly?: boolean }) {
  const results = useOutputs(project);
  const [open, setOpen] = useState<string>();
  if (!results.error && !results.data?.length) return null;
  return (
    <section aria-labelledby="project-results" className="space-y-3">
      <SectionTitle><span id="project-results">Results</span></SectionTitle>
      <ErrorNote error={results.error} />
      <ul aria-label="Results in this project" className="border-t border-line empty:hidden">
        {(results.data ?? []).map((o) => (
          <li key={o.id} className="flex items-center gap-3 border-b border-line py-1.5">
            <Button size="sm" variant="ghost" className="min-w-0 flex-1 justify-start px-1 text-fg" onClick={() => setOpen(o.id)}><span className="truncate">{o.title}</span></Button>
            <span className="text-xs text-muted">{KIND_LABEL[o.kind]} · {timeAgo(o.updated_at)}</span>
          </li>
        ))}
      </ul>
      <Sheet open={!!open} onOpenChange={(next) => !next && setOpen(undefined)} title="Result" description="Read, edit and export a saved result">
        {open && <OutputPanel key={open} id={open} readOnly={readOnly} onGone={() => setOpen(undefined)} />}
      </Sheet>
    </section>
  );
}

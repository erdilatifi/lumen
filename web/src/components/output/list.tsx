import { useNavigate } from "@tanstack/react-router";
import { useOutputs } from "@/api/outputs";
import { Button } from "@/components/ui/button";
import { ErrorNote, SectionTitle } from "@/components/ui/misc";
import { kindName } from "@/lib/markdown";
import { said } from "@/lib/said";
import { timeAgo } from "@/lib/utils";
import { OUTPUT_LIST_TEXT } from "@/text/output-list";

export function ResultsList({ project }: { project: string }) {
  const results = useOutputs(project);
  const navigate = useNavigate();
  if (!results.error && !results.data?.length) return null;
  return (
    <section aria-labelledby="project-results" className="space-y-3">
      <SectionTitle><span id="project-results">{OUTPUT_LIST_TEXT.results}</span></SectionTitle>
      <ErrorNote error={said(results.error)} />
      <ul aria-label={OUTPUT_LIST_TEXT.resultsInThisProject} className="border-t border-line empty:hidden">
        {(results.data ?? []).map((o) => (
          <li key={o.id} className="flex items-center gap-3 border-b border-line py-1.5">
            <Button size="sm" variant="ghost" className="min-w-0 flex-1 justify-start px-1 text-fg" onClick={() => void navigate({ to: "/", search: { project, result: o.id } })}><span className="truncate">{o.title}</span></Button>
            <span className="text-xs text-muted">{kindName[o.kind]} · {timeAgo(o.updated_at)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

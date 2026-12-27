import { useMutation, useQueryClient } from "@tanstack/react-query";
import { ListChecks } from "lucide-react";
import { backend } from "@/api/backend-context";
import { keys, useReviewNext } from "@/api/queries";
import type { ReviewProgress } from "@/api/types";
import { ReviewCard } from "@/components/review-card";
import { Empty, ErrorNote, ScreenHeader, Skeleton, Stat } from "@/components/ui/misc";
import { cn } from "@/lib/utils";

export function Budget({ progress }: { progress: ReviewProgress }) {
  const cells = Math.min(progress.budget, 40);
  const filled = progress.budget === 0 ? 0 : Math.round((Math.min(progress.answered_today, progress.budget) / progress.budget) * cells);
  return (
    <div className="flex items-center gap-3" aria-label={`${progress.answered_today} of ${progress.budget} reviewed today`}>
      <div className="flex gap-0.5" aria-hidden>
        {Array.from({ length: cells }, (_, i) => (
          <span key={i} className={cn("h-3 w-1.5 border", i < filled ? "border-fg bg-fg" : "border-line")} />
        ))}
      </div>
      <span className="tabular font-mono text-xs">
        {progress.answered_today} / {progress.budget} today
      </span>
    </div>
  );
}

export default function ReviewScreen() {
  const next = useReviewNext();
  const client = useQueryClient();
  const label = useMutation({
    mutationFn: ({ item, body }: { item: string; body: Parameters<ReturnType<typeof backend>["reviewLabel"]>[1] }) =>
      backend().reviewLabel(item, body),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.reviewNext }),
  });
  const data = next.data;
  const progress = data?.progress;
  return (
    <div className="mx-auto max-w-[1100px] space-y-6 px-6 py-6">
      <ScreenHeader index="08" title="Review" caption="Check claims against their sources without seeing what the checker said.">
        {progress && (
          <>
            <Stat label="Today" value={`${progress.answered_today} / ${progress.budget}`} hint="claims reviewed" />
            <Stat label="Left" value={progress.remaining} hint="daily budget" />
          </>
        )}
      </ScreenHeader>
      {backend().mode !== "live" ? (
        <Empty icon={<ListChecks />} title="Review runs on a live server" />
      ) : next.isLoading ? (
        <Skeleton className="h-72" />
      ) : next.error ? (
        <ErrorNote error={next.error} />
      ) : !data ? null : (
        <>
          <Budget progress={data.progress} />
          {data.item ? (
            <ReviewCard
              key={data.item.id}
              item={data.item}
              busy={label.isPending}
              onSubmit={(body) => label.mutate({ item: data.item!.id, body })}
            />
          ) : (
            <Empty
              icon={<ListChecks />}
              title={data.progress.remaining === 0 ? "Done for today" : "Nothing to review"}
            >
              {data.progress.remaining === 0
                ? "Today's review budget is used. More claims are waiting tomorrow."
                : "No claims are waiting for you. Disputes and sampled claims appear here."}
            </Empty>
          )}
          <ErrorNote error={label.error} />
        </>
      )}
    </div>
  );
}

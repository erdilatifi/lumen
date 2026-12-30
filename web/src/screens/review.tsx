import { useMutation, useQueryClient } from "@tanstack/react-query";
import { ListChecks } from "lucide-react";
import { backend } from "@/api/backend-context";
import { keys, useReviewNext } from "@/api/queries";
import type { ReviewProgress } from "@/api/types";
import { ReviewCard } from "@/components/review-card";
import { Empty, ErrorNote, ScreenHeader, Skeleton, Stat } from "@/components/ui/misc";
import { cn } from "@/lib/utils";
import { REVIEW } from "@/text/review";

export function Budget({ progress }: { progress: ReviewProgress }) {
  const cells = Math.min(progress.budget, 40);
  const filled = progress.budget === 0 ? 0 : Math.round((Math.min(progress.answered_today, progress.budget) / progress.budget) * cells);
  return (
    <div className="flex items-center gap-3" aria-label={REVIEW.reviewedToday(progress.answered_today, progress.budget)}>
      <div className="flex gap-0.5" aria-hidden>
        {Array.from({ length: cells }, (_, i) => (
          <span key={i} className={cn("h-3 w-1.5 border", i < filled ? "border-fg bg-fg" : "border-line")} />
        ))}
      </div>
      <span className="tabular font-mono text-xs">
        {REVIEW.countToday(progress.answered_today, progress.budget)}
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
      <ScreenHeader index="08" title={REVIEW.title} caption={REVIEW.caption}>
        {progress && (
          <>
            <Stat label={REVIEW.today} value={`${progress.answered_today} / ${progress.budget}`} hint={REVIEW.reviewed} />
            <Stat label={REVIEW.left} value={progress.remaining} hint={REVIEW.budget} />
          </>
        )}
      </ScreenHeader>
      {backend().mode !== "live" ? (
        <Empty icon={<ListChecks />} title={REVIEW.liveOnly} />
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
              title={data.progress.remaining === 0 ? REVIEW.doneToday : REVIEW.nothing}
            >
              {data.progress.remaining === 0
                ? REVIEW.budgetUsed
                : REVIEW.noClaims}
            </Empty>
          )}
          <ErrorNote error={label.error} />
        </>
      )}
    </div>
  );
}

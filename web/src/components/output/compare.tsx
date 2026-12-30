import { useComparison } from "@/api/outputs";
import { ErrorNote, Skeleton } from "@/components/ui/misc";
import type { ComparedLine } from "@/api/types";
import { nearChanges } from "@/lib/near-changes";
import { cn } from "@/lib/utils";

const MARK = { same: "", added: "+", removed: "−" };
const SPOKEN = { same: "", added: "Added: ", removed: "Removed: " };

export function Compare({ id, from, to }: { id: string; from: string; to: string }) {
  const comparison = useComparison(id, from, to);
  if (comparison.error) return <ErrorNote error={comparison.error} />;
  if (!comparison.data) return <Skeleton className="h-40" />;
  const { lines } = comparison.data;
  const count = (change: "added" | "removed") => lines.filter((line) => line.change === change).length;
  return (
    <section aria-label="What changed" className="space-y-2">
      <p role="status" className="text-xs text-muted">
        From version {comparison.data.from.number} to version {comparison.data.to.number}: {count("added")} lines added, {count("removed")} removed.
      </p>
      <ChangedLines lines={lines} />
    </section>
  );
}

export function ChangedLines({ lines }: { lines: ComparedLine[] }) {
  return (
    <div role="region" aria-label="Changed lines" tabIndex={0} className="max-h-[60vh] overflow-auto border border-line font-mono text-xs leading-6">
      {nearChanges(lines).map((line, i) =>
        "hidden" in line ? (
          <p key={i} className="border-y border-line bg-raised/50 px-3 text-faint">{line.hidden === 1 ? "1 line" : `${line.hidden} lines`} without a change</p>
        ) : (
          <p
            key={i}
            data-change={line.change}
            className={cn(
              "flex min-h-6 gap-3 whitespace-pre-wrap break-words px-3",
              line.change === "added" && "bg-supported/10",
              line.change === "removed" && "bg-unsupported/10 text-muted",
            )}
          >
            <span aria-hidden className="w-3 shrink-0 select-none text-faint">{MARK[line.change]}</span>
            <span className="min-w-0"><span className="sr-only">{SPOKEN[line.change]}</span>{line.change === "removed" ? <del>{line.text}</del> : line.text}</span>
          </p>
        ),
      )}
    </div>
  );
}

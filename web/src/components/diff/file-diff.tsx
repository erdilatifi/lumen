import { memo } from "react";
import type { TaskFilePart } from "@/api/types";
import { Exact } from "@/components/exact";
import { cn } from "@/lib/utils";
import { REVIEW } from "@/text/repository";

const LOOK = {
  both: { sign: " ", row: "" },
  old: { sign: "-", row: "bg-unsupported/10" },
  new: { sign: "+", row: "bg-supported/10" },
};

function numbered(part: TaskFilePart) {
  let old = part.old_start;
  let now = part.new_start;
  return part.lines.map((line) => ({
    ...line,
    old: line.side === "new" ? null : ++old,
    now: line.side === "old" ? null : ++now,
  }));
}

const Lines = memo(function Lines({ part, windows }: { part: TaskFilePart; windows: boolean }) {
  return (
    <table className="w-full border-collapse font-mono text-xs">
      <tbody>
        {numbered(part).map((line, i) => (
          <tr key={i} className={LOOK[line.side].row}>
            <td className="tabular w-10 select-none px-2 text-right align-top text-faint">{line.old}</td>
            <td className="tabular w-10 select-none px-2 text-right align-top text-faint">{line.now}</td>
            <td className="w-4 align-top text-muted">{LOOK[line.side].sign}</td>
            <td className="whitespace-pre-wrap break-all pr-2">
              <Exact text={windows ? line.text.slice(0, -1) : line.text} />
              {!line.ends_with_newline && <span className="ml-2 text-faint">({REVIEW.noNewline})</span>}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
});

interface FileDiffProps {
  parts: TaskFilePart[];
  chosen: ReadonlySet<number>;
  onChoose?: (part: number) => void;
}

export function FileDiff({ parts, chosen, onChoose }: FileDiffProps) {
  const windows = parts.every((part) => part.lines.every((line) => line.text.endsWith("\r")));
  return parts.map((part, i) => (
    <section key={i} aria-label={REVIEW.partLabel(i + 1, parts.length)} className={cn("border border-line", chosen.has(i) && "border-unsupported")}>
      {onChoose && (
        <label className="flex items-center gap-2 border-b border-line px-2 py-1.5 text-xs text-muted">
          <input type="checkbox" checked={chosen.has(i)} onChange={() => onChoose(i)} /> {REVIEW.part(i + 1)}
        </label>
      )}
      <Lines part={part} windows={windows} />
    </section>
  ));
}

import type { ComparedLine } from "@/api/types";

const MARK = { same: " ", added: "+", removed: "−" } as const;
const SAID = { same: "", added: "Added: ", removed: "Removed: " } as const;

export function Diff({ lines }: { lines: ComparedLine[] }) {
  if (lines.every((l) => l.change === "same")) return <p className="text-sm text-muted">The text is the same.</p>;
  return (
    <ol aria-label="Changes" className="overflow-x-auto border border-line font-mono text-xs leading-5">
      {lines.map((line, i) => (
        <li key={i} className={line.change === "added" ? "flex bg-supported/10" : line.change === "removed" ? "flex bg-unsupported/10" : "flex text-muted"}>
          <span aria-hidden className="w-6 shrink-0 select-none text-center">{MARK[line.change]}</span>
          <span className="whitespace-pre-wrap break-words pr-2">
            <span className="sr-only">{SAID[line.change]}</span>
            {line.text || " "}
          </span>
        </li>
      ))}
    </ol>
  );
}

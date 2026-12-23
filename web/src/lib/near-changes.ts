import type { Comparison } from "@/api/types";

const AROUND = 2;

type Shown = Comparison["lines"][number] | { hidden: number };

export function nearChanges(lines: Comparison["lines"]): Shown[] {
  const near = new Set<number>();
  lines.forEach((line, i) => {
    if (line.change !== "same") for (let j = i - AROUND; j <= i + AROUND; j++) near.add(j);
  });
  const out: Shown[] = [];
  lines.forEach((line, i) => {
    const last = out.at(-1);
    if (near.has(i)) out.push(line);
    else if (last && "hidden" in last) last.hidden++;
    else out.push({ hidden: 1 });
  });
  return out;
}

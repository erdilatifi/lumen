import { Fragment, type ReactNode } from "react";
import type { ClaimCheck } from "@/api/types";
import { cn } from "@/lib/utils";
import { VerdictIcon } from "./verdict";

const underline: Record<string, string> = {
  supported: "decoration-supported/70",
  partial: "decoration-partial/80 decoration-dashed",
  unsupported: "decoration-unsupported decoration-wavy",
};

const tagPattern = /\[(S\d+)\]/g;

function withChips(text: string, onCite: (tag: string) => void, active?: string | null): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  for (const m of text.matchAll(tagPattern)) {
    if (m.index > last) out.push(text.slice(last, m.index));
    const tag = m[1]!;
    out.push(
      <button
        key={`${tag}-${m.index}`}
        type="button"
        onClick={() => onCite(tag)}
        aria-label={`Show source ${tag}`}
        className={cn(
          "mx-0.5 inline-flex -translate-y-px items-center rounded-sm border px-1 align-baseline font-mono text-[10px] leading-4 no-underline transition-colors",
          active === tag ? "border-dense bg-dense/20 text-dense" : "border-line-strong text-muted hover:border-dense hover:text-dense",
        )}
      >
        {tag}
      </button>,
    );
    last = m.index + m[0].length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

export function AnswerText({
  answer,
  claims,
  streaming,
  onCite,
  activeTag,
  onFocusClaim,
  withheld = false,
}: {
  answer: string;
  claims: Record<number, ClaimCheck>;
  streaming: boolean;
  onCite: (tag: string) => void;
  activeTag?: string | null;
  onFocusClaim?: (claim: ClaimCheck | null) => void;
  withheld?: boolean;
}) {
  const chars = Array.from(answer);
  const ordered = Object.values(claims).sort((a, b) => a.start - b.start);
  const parts: ReactNode[] = [];
  let cursor = 0;
  for (const c of ordered) {
    if (c.start > cursor) parts.push(<Fragment key={`gap-${cursor}`}>{withChips(chars.slice(cursor, c.start).join(""), onCite, activeTag)}</Fragment>);
    const text = chars.slice(Math.max(c.start, cursor), c.end).join("");
    const hidden = withheld && c.verdict !== "supported";
    parts.push(
      <span
        key={`claim-${c.sentence_index}`}
        tabIndex={0}
        onMouseEnter={() => onFocusClaim?.(c)}
        onMouseLeave={() => onFocusClaim?.(null)}
        onFocus={() => onFocusClaim?.(c)}
        onBlur={() => onFocusClaim?.(null)}
        title={hidden ? "Withheld: the sources do not fully support this sentence" : undefined}
        data-withheld={hidden || undefined}
        className={cn("underline decoration-2 underline-offset-[5px] outline-none", underline[c.verdict], hidden && "text-faint")}
      >
        {withChips(text, onCite, activeTag)}
        <VerdictIcon
          verdict={c.verdict}
          className={cn(
            "ml-0.5 inline size-3 -translate-y-px",
            c.verdict === "supported" ? "text-supported" : c.verdict === "partial" ? "text-partial" : "text-unsupported",
          )}
        />
      </span>,
    );
    cursor = Math.max(cursor, c.end);
  }
  if (cursor < chars.length) {
    parts.push(
      <span key="tail" className={cn(streaming && "text-fg/80")}>
        {withChips(chars.slice(cursor).join(""), onCite, activeTag)}
      </span>,
    );
  }
  return (
    <p className="whitespace-pre-wrap text-[15px] leading-8">
      {parts}
      {streaming && <span aria-hidden className="ml-0.5 inline-block h-4 w-1.5 translate-y-0.5 animate-pulse-soft bg-dense" />}
    </p>
  );
}

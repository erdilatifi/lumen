import { Fragment, type ReactNode } from "react";
import type { CheckedClaim, ClaimCheck } from "@/api/types";
import { linkPieces, liveUrls } from "@/lib/links";
import { isShaken, STATE_LABEL, stateIn, type Standing } from "@/lib/standing";
import { cn } from "@/lib/utils";
import { StateIcon } from "./evidence/state";
import { VerdictIcon } from "./verdict";
import { ANSWER_TEXT } from "@/text/answer";
import { ANSWER_WORDS } from "@/text/answer";

const underline: Record<string, string> = {
  supported: "decoration-supported/70",
  partial: "decoration-partial/80 decoration-dashed",
  unsupported: "decoration-unsupported decoration-wavy",
};

const tagPattern = /\[(S\d+)\]/g;

type Cites = { onCite: (tag: string) => void; active?: string | null; suspect: Set<string>; live: Set<string> };

function withLinks(text: string, live: Set<string>, key: string): ReactNode[] {
  return linkPieces(text, live).map((p, i) =>
    p.url && p.live ? (
      <a key={`${key}-${i}`} href={p.url} target="_blank" rel="noopener noreferrer nofollow" className="underline decoration-dotted">
        {p.text}
      </a>
    ) : p.url ? (
      <span key={`${key}-${i}`} title={ANSWER_TEXT.notALinkThis} className="text-muted">
        {p.text}
      </span>
    ) : (
      p.text
    ),
  );
}

function withChips(text: string, cites: Cites): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  for (const m of text.matchAll(tagPattern)) {
    if (m.index > last) out.push(...withLinks(text.slice(last, m.index), cites.live, `t${last}`));
    const tag = m[1]!;
    const suspect = cites.suspect.has(tag);
    out.push(
      <button
        key={`${tag}-${m.index}`}
        type="button"
        onClick={() => cites.onCite(tag)}
        onKeyDown={(e) => {
          if (e.key === "Escape" && cites.active === tag) cites.onCite(tag);
        }}
        aria-pressed={cites.active === undefined ? undefined : cites.active === tag}
        aria-label={suspect ? ANSWER_TEXT.showSuspectSource(tag) : ANSWER_TEXT.showSource(tag)}
        title={suspect ? ANSWER_TEXT.thisSourceContainsText : undefined}
        className={cn(
          "mx-0.5 inline-flex -translate-y-px items-center rounded-sm border px-1 align-baseline font-mono text-[0.625rem] leading-4 no-underline transition-colors",
          cites.active === tag ? "border-dense bg-dense/20 text-dense" : "border-line-strong text-muted hover:border-dense hover:text-dense",
          suspect && "border-dashed border-unsupported",
        )}
      >
        {tag}
        {suspect && "!"}
      </button>,
    );
    last = m.index + m[0].length;
  }
  if (last < text.length) out.push(...withLinks(text.slice(last), cites.live, `t${last}`));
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
  suspect = [],
  standing,
}: {
  answer: string;
  claims: Record<number, CheckedClaim>;
  streaming: boolean;
  onCite: (tag: string) => void;
  activeTag?: string | null;
  onFocusClaim?: (claim: ClaimCheck | null) => void;
  withheld?: boolean;
  suspect?: string[];
  standing?: Standing;
}) {
  const chars = Array.from(answer);
  const ordered = Object.values(claims).sort((a, b) => a.start - b.start);
  const cited = ordered.filter((c) => c.verdict === "supported").flatMap((c) => c.evidence.map((e) => e.text));
  const cites: Cites = { onCite, active: activeTag, suspect: new Set(suspect), live: liveUrls(cited) };
  const parts: ReactNode[] = [];
  let cursor = 0;
  for (const c of ordered) {
    if (c.start > cursor) parts.push(<Fragment key={`gap-${cursor}`}>{withChips(chars.slice(cursor, c.start).join(""), cites)}</Fragment>);
    const text = chars.slice(Math.max(c.start, cursor), c.end).join("");
    const hidden = withheld && c.verdict !== "supported";
    const state = stateIn(standing, c.sentence_index);
    const changed = isShaken(state) ? state : undefined;
    const unsure = state === "unknown" && c.verdict === "supported";
    const stale = c.status === "stale";
    const contradicted = c.status === "contradicted";
    const reviewed = c.memory ? ANSWER_WORDS.verifiedByReviewOn(new Date(c.memory.verified_at).toISOString().slice(0, 10)) : undefined;
    parts.push(
      <span
        key={`claim-${c.sentence_index}`}
        tabIndex={0}
        onMouseEnter={() => onFocusClaim?.(c)}
        onMouseLeave={() => onFocusClaim?.(null)}
        onFocus={() => onFocusClaim?.(c)}
        onBlur={() => onFocusClaim?.(null)}
        title={
          hidden
            ? ANSWER_TEXT.withheldTheSourcesDo
            : changed
              ? ANSWER_TEXT.changedAfter(STATE_LABEL[changed])
            : stale
              ? ANSWER_TEXT.staleTheSupportingDocument
            : unsure
              ? STATE_LABEL.unknown
              : contradicted
                ? ANSWER_TEXT.contradictedTheCitedSource
                : reviewed
        }
        data-stale={stale || undefined}
        data-contradicted={contradicted || undefined}
        data-changed={changed}
        data-withheld={hidden || undefined}
        data-reviewed={reviewed ? true : undefined}
        className={cn("underline decoration-2 underline-offset-[5px]", changed ? "decoration-partial/80 decoration-dashed" : unsure ? "decoration-muted" : underline[c.verdict], stale && "decoration-dashed", hidden && "text-faint")}
      >
        {withChips(text, cites)}
        {changed || unsure ? (
          <StateIcon state={changed ?? "unknown"} className={cn("ml-0.5 inline size-3 -translate-y-px", unsure ? "text-muted" : changed === "dirty" ? "text-partial" : "text-unsupported")} />
        ) : (
          <VerdictIcon
            verdict={c.verdict}
            className={cn(
              "ml-0.5 inline size-3 -translate-y-px",
              c.verdict === "supported" ? "text-supported" : c.verdict === "partial" ? "text-partial" : "text-unsupported",
            )}
          />
        )}
        {stale && <span className="ml-1 align-super font-mono text-[0.625rem] uppercase tracking-wider text-muted">{ANSWER_TEXT.stale}</span>}
        {reviewed && !hidden && !changed && (
          <span title={reviewed} className="ml-1 align-super font-mono text-[0.625rem] uppercase tracking-wider text-muted">
            {ANSWER_TEXT.reviewed}
          </span>
        )}
        {contradicted && !hidden && (
          <span className="ml-1 align-super font-mono text-[0.625rem] uppercase tracking-wider text-unsupported">{ANSWER_TEXT.contradicted}</span>
        )}
      </span>,
    );
    cursor = Math.max(cursor, c.end);
  }
  if (cursor < chars.length) {
    parts.push(
      <span key="tail" className={cn(streaming && "text-fg/80")}>
        {withChips(chars.slice(cursor).join(""), cites)}
      </span>,
    );
  }
  return (
    <p className="whitespace-pre-wrap text-[0.9375rem] leading-8">
      {parts}
      {streaming && <span aria-hidden className="ml-0.5 inline-block h-4 w-1.5 translate-y-0.5 animate-pulse-soft bg-dense" />}
    </p>
  );
}

import { useMemo, useRef } from "react";
import { cn } from "@/lib/utils";
import { SPAN_PICKER_TEXT } from "@/text/span-picker";

interface CharSpan {
  start: number;
  end: number;
}

function codePointOffset(container: HTMLElement, node: Node, offset: number) {
  const range = document.createRange();
  range.selectNodeContents(container);
  range.setEnd(node, offset);
  return Array.from(range.toString()).length;
}

export function SpanPicker({
  text,
  spans,
  onPick,
  radius = 1500,
}: {
  text: string;
  spans: CharSpan[];
  onPick?: (span: CharSpan) => void;
  radius?: number;
}) {
  const ref = useRef<HTMLPreElement>(null);
  const chars = useMemo(() => Array.from(text), [text]);
  const first = spans[0];
  const from = Math.max(0, (first?.start ?? 0) - radius);
  const to = Math.min(chars.length, (first?.end ?? radius * 2) + radius);

  const pieces = useMemo(() => {
    const marks = spans.filter((s) => s.end > from && s.start < to).sort((a, b) => a.start - b.start);
    const out: { text: string; gold: boolean }[] = [];
    let cursor = from;
    for (const m of marks) {
      const s = Math.max(m.start, cursor);
      if (s > cursor) out.push({ text: chars.slice(cursor, s).join(""), gold: false });
      out.push({ text: chars.slice(s, Math.min(m.end, to)).join(""), gold: true });
      cursor = Math.min(m.end, to);
    }
    if (cursor < to) out.push({ text: chars.slice(cursor, to).join(""), gold: false });
    return out;
  }, [chars, spans, from, to]);

  const onMouseUp = () => {
    const sel = document.getSelection();
    const el = ref.current;
    if (!onPick || !sel || sel.isCollapsed || !el || !sel.anchorNode || !el.contains(sel.anchorNode)) return;
    const range = sel.getRangeAt(0);
    const a = codePointOffset(el, range.startContainer, range.startOffset);
    const b = codePointOffset(el, range.endContainer, range.endOffset);
    if (b > a) onPick({ start: from + a, end: from + b });
    sel.removeAllRanges();
  };

  return (
    <div>
      <pre
        ref={ref}
        onMouseUp={onMouseUp}
        className={cn(
          "max-h-[45vh] overflow-auto whitespace-pre-wrap rounded-lg border border-line bg-bg p-4 font-mono text-[0.75rem] leading-6",
          onPick && "cursor-text selection:bg-dense/30",
        )}
      >
        {pieces.map((p, i) =>
          p.gold ? (
            <mark key={i} className="rounded-sm bg-supported/20 text-fg ring-1 ring-supported/40">{p.text}</mark>
          ) : (
            <span key={i}>{p.text}</span>
          ),
        )}
      </pre>
      <p className="mt-1.5 text-[0.6875rem] text-faint">
        {SPAN_PICKER_TEXT.range(from.toLocaleString(), to.toLocaleString(), chars.length.toLocaleString())}
        {onPick && " Select text in the passage to set it as the gold span."}
      </p>
    </div>
  );
}

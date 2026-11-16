import { useLayoutEffect, useRef, type ReactNode } from "react";
import { placeTip } from "./tip";

export function HoverTip({ x, y, children }: { x: number; y: number; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    const parent = el?.offsetParent as HTMLElement | null;
    if (!el || !parent) return;
    const { left, top } = placeTip(x, y, { width: el.offsetWidth, height: el.offsetHeight }, { width: parent.clientWidth, height: parent.clientHeight });
    el.style.left = `${left}px`;
    el.style.top = `${top}px`;
  });
  return (
    <div
      ref={ref}
      role="tooltip"
      className="pointer-events-none absolute left-0 top-0 z-20 w-max max-w-72 border border-line-strong bg-bg/95 px-3 py-2 text-xs leading-5 text-fg shadow-lg backdrop-blur"
    >
      {children}
    </div>
  );
}

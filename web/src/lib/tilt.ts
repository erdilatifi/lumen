import type { PointerEvent } from "react";
import { prefersReducedMotion } from "@/observatory/palette";

const MAX_DEG = 5;

function onPointerMove(e: PointerEvent<HTMLElement>) {
  if (e.pointerType !== "mouse" || prefersReducedMotion()) return;
  const el = e.currentTarget;
  const r = el.getBoundingClientRect();
  const x = (e.clientX - r.left) / r.width;
  const y = (e.clientY - r.top) / r.height;
  el.style.setProperty("--ry", `${((x - 0.5) * MAX_DEG * 2).toFixed(2)}deg`);
  el.style.setProperty("--rx", `${((0.5 - y) * MAX_DEG * 2).toFixed(2)}deg`);
  el.style.setProperty("--mx", `${(x * 100).toFixed(1)}%`);
  el.style.setProperty("--my", `${(y * 100).toFixed(1)}%`);
}

function onPointerLeave(e: PointerEvent<HTMLElement>) {
  const el = e.currentTarget;
  for (const name of ["--rx", "--ry", "--mx", "--my"]) el.style.removeProperty(name);
}

export const tilt = { onPointerMove, onPointerLeave };

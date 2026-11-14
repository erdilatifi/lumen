import { useEffect, useRef } from "react";
import type { Link, Styling } from "./model";
import { rgbCss } from "./palette";

export interface PlaneProps {
  positions: Float32Array;
  styling: Styling;
  links: Link[];
  anchor: [number, number, number] | null;
  selected: number | null;
  labels: { position: [number, number, number]; text: string }[];
  onHover: (index: number | null, x: number, y: number) => void;
  onSelect: (index: number | null) => void;
}

const PAD = 28;

export function Plane({ positions, styling, links, anchor, selected, labels, onHover, onSelect }: PlaneProps) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const project = useRef<(x: number, y: number) => [number, number]>(() => [0, 0]);

  useEffect(() => {
    const el = canvas.current;
    if (!el) return;
    const draw = () => {
      const dpr = window.devicePixelRatio || 1;
      const { width, height } = el.getBoundingClientRect();
      el.width = Math.round(width * dpr);
      el.height = Math.round(height * dpr);
      const ctx = el.getContext("2d");
      if (!ctx) return;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, width, height);
      const scale = (Math.min(width, height) - PAD * 2) / 2;
      const to = (x: number, y: number): [number, number] => [width / 2 + x * scale, height / 2 - y * scale];
      project.current = to;
      const count = positions.length / 3;
      const order = Array.from({ length: count }, (_, i) => i).sort((a, b) => (styling.alphas[a] ?? 0) - (styling.alphas[b] ?? 0));
      if (anchor) {
        const [ax, ay] = to(anchor[0], anchor[1]);
        for (const l of links) {
          const [bx, by] = to(positions[l.to * 3]!, positions[l.to * 3 + 1]!);
          ctx.strokeStyle = rgbCss(l.color, 0.25 + l.strength * 0.45);
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.moveTo(ax, ay);
          ctx.lineTo(bx, by);
          ctx.stroke();
        }
      }
      for (const i of order) {
        const [x, y] = to(positions[i * 3]!, positions[i * 3 + 1]!);
        const r = Math.max(1.2, (styling.sizes[i] ?? 1) * 1.9);
        ctx.fillStyle = rgbCss([styling.colors[i * 3]!, styling.colors[i * 3 + 1]!, styling.colors[i * 3 + 2]!], styling.alphas[i] ?? 1);
        ctx.beginPath();
        ctx.arc(x, y, r, 0, Math.PI * 2);
        ctx.fill();
      }
      const fg = getComputedStyle(document.documentElement).getPropertyValue("--fg") || "#e6edf5";
      const muted = getComputedStyle(document.documentElement).getPropertyValue("--muted") || "#9aa7b8";
      for (const mark of [anchor, selected !== null ? [positions[selected * 3]!, positions[selected * 3 + 1]!, 0] : null]) {
        if (!mark) continue;
        const [x, y] = to(mark[0]!, mark[1]!);
        ctx.strokeStyle = fg;
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.arc(x, y, 7, 0, Math.PI * 2);
        ctx.stroke();
      }
      ctx.font = "11px \"Geist Variable\", ui-sans-serif, system-ui";
      ctx.textAlign = "center";
      ctx.fillStyle = muted;
      for (const l of labels) {
        const [x, y] = to(l.position[0], l.position[1]);
        ctx.fillText(l.text, x, y - 10);
      }
    };
    draw();
    const observer = new ResizeObserver(draw);
    observer.observe(el);
    return () => observer.disconnect();
  }, [positions, styling, links, anchor, selected, labels]);

  const nearest = (clientX: number, clientY: number) => {
    const el = canvas.current;
    if (!el) return null;
    const rect = el.getBoundingClientRect();
    const mx = clientX - rect.left;
    const my = clientY - rect.top;
    let best: number | null = null;
    let bestD = 64;
    for (let i = 0; i < positions.length / 3; i++) {
      if ((styling.alphas[i] ?? 0) < 0.2) continue;
      const [x, y] = project.current(positions[i * 3]!, positions[i * 3 + 1]!);
      const d = (x - mx) ** 2 + (y - my) ** 2;
      if (d < bestD) {
        bestD = d;
        best = i;
      }
    }
    return best;
  };

  return (
    <canvas
      ref={canvas}
      className="size-full"
      role="img"
      aria-label="Two-dimensional map of every chunk in the index"
      onMouseMove={(e) => onHover(nearest(e.clientX, e.clientY), e.nativeEvent.offsetX, e.nativeEvent.offsetY)}
      onMouseLeave={() => onHover(null, 0, 0)}
      onClick={(e) => onSelect(nearest(e.clientX, e.clientY))}
    />
  );
}

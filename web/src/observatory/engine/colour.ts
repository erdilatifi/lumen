import type { ProjectionBuffer } from "@/lib/projection";
import { clusterColor, type Located, type Palette, type Rgb, type Styling } from "../model";

export type ColourBy = "topic" | "document" | "score" | "verdict";

export const COLOUR_BY: { key: ColourBy; label: string; hint: string }[] = [
  { key: "topic", label: "Topic", hint: "Tint is the k-means cluster of the chunk's embedding." },
  { key: "document", label: "Document", hint: "Brightness steps by document; the picked chunk's document is threaded in reading order." },
  { key: "score", label: "Score", hint: "Brightness is the fused retrieval score of the last question; dim chunks were not retrieved." },
  { key: "verdict", label: "Verdict", hint: "Only cited chunks keep colour: supported, partly supported or unsupported." },
];

export interface StyleInput {
  colourBy: ColourBy;
  focus: number | null;
  located: Located[];
  thread: number[];
}

function blank(count: number): Styling {
  return { colors: new Float32Array(count * 3), sizes: new Float32Array(count), alphas: new Float32Array(count) };
}

function paint(s: Styling, i: number, color: Rgb, size: number, alpha: number) {
  s.colors.set(color, i * 3);
  s.sizes[i] = size;
  s.alphas[i] = alpha;
}

const mix = (a: Rgb, b: Rgb, t: number): Rgb => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];

export function documentShade(doc: number, palette: Palette): Rgb {
  const h = Math.sin((doc + 1) * 78.233) * 43758.5453;
  const step = Math.floor((h - Math.floor(h)) * 5) / 4;
  const ink: Rgb = palette.dark ? [1, 1, 1] : [0, 0, 0];
  return mix(palette.faint, ink, 0.15 + step * 0.7);
}

export function scoreRamp(t: number, palette: Palette): Rgb {
  const ink: Rgb = palette.dark ? [1, 1, 1] : [0, 0, 0];
  return t < 0.6 ? mix(palette.faint, palette.dense, t / 0.6) : mix(palette.dense, ink, (t - 0.6) / 0.4);
}

export function baseStyle(p: ProjectionBuffer, palette: Palette, input: StyleInput): Styling {
  const s = blank(p.count);
  const query = input.located.length > 0;
  const backdrop = query ? 0.2 : 0.85;
  const ink: Rgb = palette.dark ? [1, 1, 1] : [0, 0, 0];
  for (let i = 0; i < p.count; i++) {
    const inFocus = input.focus === null || p.clusters[i] === input.focus;
    const size = inFocus ? 1 : 0.7;
    const alpha = inFocus ? backdrop : 0.1;
    if (input.colourBy === "topic") paint(s, i, clusterColor(p, palette, i), size, alpha);
    else if (input.colourBy === "document") paint(s, i, documentShade(p.documents[i] ?? 0, palette), size, alpha);
    else paint(s, i, palette.faint, size * 0.9, query ? 0.14 : 0.5);
  }
  if (input.colourBy === "document") input.thread.forEach((i) => paint(s, i, ink, 1.5, 1));
  const max = Math.max(1e-6, ...input.located.map((l) => l.hit.fused_score));
  for (const { hit, index } of input.located) {
    const t = Math.max(0, Math.min(1, hit.fused_score / max));
    if (input.colourBy === "score") paint(s, index, scoreRamp(t, palette), 1 + t * 1.4, 0.55 + t * 0.45);
    else if (input.colourBy === "verdict") paint(s, index, mix(palette.faint, ink, 0.4), 1.1, 0.7);
    else {
      s.sizes[index] = 1.2;
      s.alphas[index] = 0.6;
    }
  }
  return s;
}

export function documentThread(p: ProjectionBuffer, index: number | null): number[] {
  if (index === null) return [];
  const doc = p.documents[index];
  const out: number[] = [];
  for (let i = 0; i < p.count; i++) if (p.documents[i] === doc) out.push(i);
  return out.sort((a, b) => (p.starts[a] ?? 0) - (p.starts[b] ?? 0));
}

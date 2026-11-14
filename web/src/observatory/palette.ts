import { clusterColors, hexToRgb, type Palette } from "./model";

export function readPalette(clusterCount: number): Palette {
  const style = getComputedStyle(document.documentElement);
  const dark = document.documentElement.classList.contains("dark");
  const css = (name: string, fallback: string) => hexToRgb(style.getPropertyValue(name) || fallback);
  return {
    dark,
    dense: css("--dense", "#5ad8ff"),
    keyword: css("--keyword", "#ffb547"),
    fused: css("--fused", "#f2f6fb"),
    supported: css("--supported", "#4ade80"),
    partial: css("--partial", "#f5c451"),
    unsupported: css("--unsupported", "#fb7192"),
    faint: css("--faint", "#6f7c8e"),
    clusters: clusterColors(clusterCount, dark),
  };
}

export function rgbCss([r, g, b]: [number, number, number], alpha = 1) {
  return `rgb(${Math.round(r * 255)} ${Math.round(g * 255)} ${Math.round(b * 255)} / ${alpha})`;
}

export function webglAvailable() {
  try {
    const canvas = document.createElement("canvas");
    return !!(canvas.getContext("webgl2") ?? canvas.getContext("webgl"));
  } catch {
    return false;
  }
}

export const prefersReducedMotion = () =>
  typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true;

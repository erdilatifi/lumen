import type { Profile, Shape } from "./corpus";
import type { ColorBy } from "./detail";
import type { LayoutKind } from "./layouts";

export type LabelDensity = "off" | "key" | "all";

export interface Prefs {
  layout: LayoutKind;
  detail: number | null;
  labels: LabelDensity;
  colorBy: ColorBy;
  spacing: number;
}

export const LAYOUTS: LayoutKind[] = ["clusters", "order", "source", "relevance"];
export const COLOR_BY: ColorBy[] = ["cluster", "document", "source", "order", "relevance"];
export const LABEL_DENSITIES: LabelDensity[] = ["off", "key", "all"];
export const LABEL_COUNT: Record<LabelDensity, number> = { off: 0, key: 6, all: 18 };

const AUTO_BUDGET = 6000;

const BY_SHAPE: Record<Shape, Pick<Prefs, "layout" | "colorBy">> = {
  book: { layout: "order", colorBy: "cluster" },
  papers: { layout: "order", colorBy: "document" },
  repo: { layout: "source", colorBy: "source" },
  library: { layout: "clusters", colorBy: "cluster" },
};

export function defaultPrefs(profile: Profile): Prefs {
  return { ...BY_SHAPE[profile.shape], detail: null, labels: "key", spacing: 0.5 };
}

export function detailBudget(detail: number | null, count: number): number {
  return detail === null ? Math.min(count, AUTO_BUDGET) : Math.max(1, Math.round(detail * count));
}

const key = (collection: string) => `lumen.observatory.${collection}`;

const unit = (v: unknown): v is number => typeof v === "number" && v >= 0 && v <= 1;

export function parsePrefs(raw: unknown, fallback: Prefs): Prefs {
  if (!raw || typeof raw !== "object") return fallback;
  const r = raw as Record<string, unknown>;
  return {
    layout: LAYOUTS.includes(r.layout as LayoutKind) ? (r.layout as LayoutKind) : fallback.layout,
    detail: r.detail === null || unit(r.detail) ? (r.detail as number | null) : fallback.detail,
    labels: LABEL_DENSITIES.includes(r.labels as LabelDensity) ? (r.labels as LabelDensity) : fallback.labels,
    colorBy: COLOR_BY.includes(r.colorBy as ColorBy) ? (r.colorBy as ColorBy) : fallback.colorBy,
    spacing: unit(r.spacing) ? r.spacing : fallback.spacing,
  };
}

export function loadPrefs(collection: string, profile: Profile): Prefs {
  const fallback = defaultPrefs(profile);
  try {
    const stored = localStorage.getItem(key(collection));
    return stored ? parsePrefs(JSON.parse(stored), fallback) : fallback;
  } catch {
    return fallback;
  }
}

export function savePrefs(collection: string, prefs: Prefs) {
  try {
    localStorage.setItem(key(collection), JSON.stringify(prefs));
  } catch {
    return;
  }
}

export function clearPrefs(collection: string) {
  try {
    localStorage.removeItem(key(collection));
  } catch {
    return;
  }
}

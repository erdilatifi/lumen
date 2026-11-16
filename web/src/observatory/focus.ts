export interface Focus {
  point: number | null;
  region: number | null;
}

export const NO_FOCUS: Focus = { point: null, region: null };

export function pinPoint(focus: Focus, point: number | null): Focus {
  if (point === null || point === focus.point) return NO_FOCUS;
  return { ...focus, point };
}

export function pinRegion(focus: Focus, region: number | null): Focus {
  return { ...focus, region: region === focus.region ? null : region };
}

export function isFocused(focus: Focus): boolean {
  return focus.point !== null || focus.region !== null;
}

export function litFocus(pinned: Focus, hovered: number | null, regionOf: (point: number) => number | null): Focus {
  const point = hovered ?? pinned.point;
  const anchor = pinned.point ?? hovered;
  return { point, region: pinned.region ?? (anchor === null ? null : regionOf(anchor)) };
}

interface Size {
  width: number;
  height: number;
}

const GAP = 14;
const MARGIN = 8;

export function placeTip(x: number, y: number, tip: Size, bounds: Size): { left: number; top: number } {
  const right = x + GAP + tip.width + MARGIN <= bounds.width;
  const below = y + GAP + tip.height + MARGIN <= bounds.height;
  const left = right ? x + GAP : x - GAP - tip.width;
  const top = below ? y + GAP : y - GAP - tip.height;
  return {
    left: Math.max(MARGIN, Math.min(left, bounds.width - tip.width - MARGIN)),
    top: Math.max(MARGIN, Math.min(top, bounds.height - tip.height - MARGIN)),
  };
}

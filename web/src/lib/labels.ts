type Anchor = { id: string; x: number; y: number; text: string };
type Placed = { id: string; x: number; y: number; anchor: "start" | "end"; box: Box };
type Box = { x0: number; y0: number; x1: number; y1: number };

const CHAR_W = 6.1;
const LINE_H = 12;
const GAP = 8;

function labelBox(x: number, y: number, text: string, anchor: "start" | "end"): Box {
  const width = text.length * CHAR_W;
  const x0 = anchor === "start" ? x : x - width;
  return { x0, y0: y - LINE_H + 2, x1: x0 + width, y1: y + 2 };
}

const overlaps = (a: Box, b: Box) => a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1;
const inside = (b: Box, w: number, h: number) => b.x0 >= 0 && b.x1 <= w && b.y0 >= 0 && b.y1 <= h;

export function placeLabels(anchors: Anchor[], width: number, height: number): Placed[] {
  const dots: Box[] = anchors.map((a) => ({ x0: a.x - 5, y0: a.y - 5, x1: a.x + 5, y1: a.y + 5 }));
  const placed: Placed[] = [];
  for (const a of anchors) {
    const spots: [number, number, "start" | "end"][] = [
      [a.x + GAP, a.y - GAP, "start"],
      [a.x + GAP, a.y + GAP + LINE_H - 4, "start"],
      [a.x - GAP, a.y - GAP, "end"],
      [a.x - GAP, a.y + GAP + LINE_H - 4, "end"],
    ];
    for (const [x, y, anchor] of spots) {
      const box = labelBox(x, y, a.text, anchor);
      const free = inside(box, width, height) && !placed.some((p) => overlaps(p.box, box)) && !dots.some((d) => overlaps(d, box));
      if (free) {
        placed.push({ id: a.id, x, y, anchor, box });
        break;
      }
    }
  }
  return placed;
}

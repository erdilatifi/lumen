export function encode(points: { pk: number; xyz: [number, number, number]; doc: number; cluster: number; start: number; end: number }[]) {
  const n = points.length;
  const buffer = new ArrayBuffer(8 + n * 22);
  const view = new DataView(buffer);
  "LMN2".split("").forEach((c, i) => view.setUint8(i, c.charCodeAt(0)));
  view.setUint32(4, n, true);
  let o = 8;
  points.forEach((p) => (view.setUint32(o, p.pk, true), (o += 4)));
  points.forEach((p) => p.xyz.forEach((v) => (view.setUint16(o, Math.round(v * 65535), true), (o += 2))));
  points.forEach((p) => (view.setUint16(o, p.doc, true), (o += 2)));
  points.forEach((p) => (view.setUint16(o, p.cluster, true), (o += 2)));
  points.forEach((p) => (view.setUint32(o, p.start, true), (o += 4)));
  points.forEach((p) => (view.setUint32(o, p.end, true), (o += 4)));
  return buffer;
}

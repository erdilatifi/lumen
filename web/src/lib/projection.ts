import { PROJECTION_WORDS } from "@/text/projection";

export interface ProjectionBuffer {
  count: number;
  pks: Uint32Array;
  positions: Float32Array;
  documents: Uint16Array;
  clusters: Uint16Array;
  starts: Uint32Array;
  ends: Uint32Array;
}

export function decodeProjection(buffer: ArrayBuffer, bounds: number[]): ProjectionBuffer {
  const view = new DataView(buffer);
  const magic = String.fromCharCode(...new Uint8Array(buffer, 0, 4));
  if (magic !== "LMN2") throw new Error(PROJECTION_WORDS.unknownProjectionFormat(magic));
  const count = view.getUint32(4, true);
  let offset = 8;
  const pks = new Uint32Array(count);
  for (let i = 0; i < count; i++, offset += 4) pks[i] = view.getUint32(offset, true);
  const positions = new Float32Array(count * 3);
  const [x0 = 0, y0 = 0, z0 = 0, x1 = 1, y1 = 1, z1 = 1] = bounds;
  const lo = [x0, y0, z0];
  const span = [x1 - x0 || 1, y1 - y0 || 1, z1 - z0 || 1];
  const centre = lo.map((l, a) => l + (span[a] ?? 1) / 2);
  const scale = 2 / Math.max(...span);
  for (let i = 0; i < count * 3; i++, offset += 2) {
    const axis = i % 3;
    const raw = (lo[axis] ?? 0) + (view.getUint16(offset, true) / 65535) * (span[axis] ?? 1);
    positions[i] = (raw - (centre[axis] ?? 0)) * scale;
  }
  const documents = new Uint16Array(count);
  for (let i = 0; i < count; i++, offset += 2) documents[i] = view.getUint16(offset, true);
  const clusters = new Uint16Array(count);
  for (let i = 0; i < count; i++, offset += 2) clusters[i] = view.getUint16(offset, true);
  const starts = new Uint32Array(count);
  for (let i = 0; i < count; i++, offset += 4) starts[i] = view.getUint32(offset, true);
  const ends = new Uint32Array(count);
  for (let i = 0; i < count; i++, offset += 4) ends[i] = view.getUint32(offset, true);
  return { count, pks, positions, documents, clusters, starts, ends };
}

export function indexOfPk(projection: ProjectionBuffer): Map<number, number> {
  const map = new Map<number, number>();
  projection.pks.forEach((pk, i) => map.set(pk, i));
  return map;
}

export function weightedCentre(projection: ProjectionBuffer, members: { index: number; weight: number }[]) {
  const out: [number, number, number] = [0, 0, 0];
  let total = 0;
  for (const { index, weight } of members) {
    const w = Math.max(weight, 1e-3);
    for (let a = 0; a < 3; a++) out[a as 0 | 1 | 2] += (projection.positions[index * 3 + a] ?? 0) * w;
    total += w;
  }
  return total ? (out.map((v) => v / total) as [number, number, number]) : out;
}

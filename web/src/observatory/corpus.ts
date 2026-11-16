import type { ProjectionBuffer } from "@/lib/projection";

export type Shape = "book" | "papers" | "repo" | "library";

export interface Profile {
  shape: Shape;
  chunks: number;
  documents: number;
  sources: number;
  dominant: number;
}

export interface Reading {
  order: Uint32Array;
  offsets: Uint32Array;
}

const CODE = /\.(rs|py|pyi|ts|tsx|js|jsx|mjs|go|java|kt|c|cc|cpp|h|hpp|cs|rb|swift|scala|sh|toml|ya?ml)$/i;

export function readingOrder(documents: ArrayLike<number>, starts: ArrayLike<number>): Reading {
  const n = documents.length;
  let top = 0;
  for (let i = 0; i < n; i++) top = Math.max(top, documents[i]!);
  const offsets = new Uint32Array(n ? top + 2 : 1);
  for (let i = 0; i < n; i++) offsets[documents[i]! + 1]!++;
  for (let d = 1; d < offsets.length; d++) offsets[d]! += offsets[d - 1]!;
  const cursor = offsets.slice(0, -1);
  const order = new Uint32Array(n);
  for (let i = 0; i < n; i++) order[cursor[documents[i]!]!++] = i;
  for (let d = 0; d + 1 < offsets.length; d++) {
    const from = offsets[d]!;
    const to = offsets[d + 1]!;
    if (to - from > 1) order.subarray(from, to).sort((a, b) => starts[a]! - starts[b]!);
  }
  return { order, offsets };
}

export function documentLengths(reading: Reading): Uint32Array {
  const out = new Uint32Array(Math.max(0, reading.offsets.length - 1));
  for (let d = 0; d < out.length; d++) out[d] = reading.offsets[d + 1]! - reading.offsets[d]!;
  return out;
}

export function sourceKey(uri: string): string {
  const url = /^[a-z][a-z0-9+.-]*:\/\/([^/?#]+)(\/[^/?#]+)?/i.exec(uri);
  if (url) return `${url[1]}${url[2] ?? ""}`;
  const parts = uri.replace(/^file:\/*/i, "").replace(/\\/g, "/").split("/").filter(Boolean);
  return parts.length > 1 ? parts.slice(-3, -1).join("/") : "·";
}

export interface Sources {
  keys: string[];
  ofDocument: Uint16Array;
}

export function groupSources(uris: string[]): Sources {
  const index = new Map<string, number>();
  const ofDocument = new Uint16Array(uris.length);
  uris.forEach((uri, d) => {
    const key = sourceKey(uri);
    let g = index.get(key);
    if (g === undefined) {
      g = index.size;
      index.set(key, g);
    }
    ofDocument[d] = g;
  });
  return { keys: [...index.keys()], ofDocument };
}

export function profileCorpus(lengths: ArrayLike<number>, uris: string[], sources: number): Profile {
  let chunks = 0;
  let largest = 0;
  let documents = 0;
  let code = 0;
  for (let d = 0; d < lengths.length; d++) {
    const n = lengths[d]!;
    if (!n) continue;
    documents++;
    chunks += n;
    largest = Math.max(largest, n);
    if (CODE.test(uris[d] ?? "")) code++;
  }
  const dominant = chunks ? largest / chunks : 0;
  const shape: Shape = documents <= 2 || dominant >= 0.5 ? "book" : code / documents >= 0.5 ? "repo" : documents <= 40 ? "papers" : "library";
  return { shape, chunks, documents, sources, dominant };
}

export interface Corpus {
  count: number;
  positions: Float32Array;
  clusters: Uint16Array;
  documents: Uint16Array;
  reading: Reading;
  lengths: Uint32Array;
  sources: Sources;
  titles: string[];
  uris: string[];
  clusterLabels: Map<number, string>;
  profile: Profile;
}

export interface CorpusMeta {
  documents: { title: string; uri: string }[];
  clusters: { id: number; label: string }[];
}

export function buildCorpus(buffer: ProjectionBuffer, meta: CorpusMeta): Corpus {
  const reading = readingOrder(buffer.documents, buffer.starts);
  const lengths = documentLengths(reading);
  const uris = meta.documents.map((d) => d.uri);
  const sources = groupSources(uris);
  return {
    count: buffer.count,
    positions: buffer.positions,
    clusters: buffer.clusters,
    documents: buffer.documents,
    reading,
    lengths,
    sources,
    titles: meta.documents.map((d) => d.title || d.uri),
    uris,
    clusterLabels: new Map(meta.clusters.map((c) => [c.id, c.label])),
    profile: profileCorpus(lengths, uris, sources.keys.length),
  };
}

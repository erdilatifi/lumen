import { describe, expect, it } from "vitest";
import type { Hit } from "@/api/types";
import type { ProjectionBuffer } from "@/lib/projection";
import { buildCorpus, groupSources, profileCorpus, readingOrder, sourceKey } from "./corpus";
import { applyDetail, detailWeights, tints } from "./detail";
import { citedChunks, clusterLayout, layoutCorpus, orderLayout, relevanceLayout, relevanceTiers, sourceLayout, TIER } from "./layouts";
import type { Palette } from "./model";
import { defaultPrefs, detailBudget, parsePrefs } from "./prefs";

function projection(points: { doc: number; cluster: number; start: number; xyz?: [number, number, number] }[]): ProjectionBuffer {
  const n = points.length;
  const positions = new Float32Array(n * 3);
  points.forEach((p, i) => positions.set(p.xyz ?? [Math.cos(i), Math.sin(i * 1.3), Math.cos(i * 0.7)], i * 3));
  return {
    count: n,
    pks: Uint32Array.from(points, (_, i) => i + 1),
    positions,
    documents: Uint16Array.from(points, (p) => p.doc),
    clusters: Uint16Array.from(points, (p) => p.cluster),
    starts: Uint32Array.from(points, (p) => p.start),
    ends: Uint32Array.from(points, (p) => p.start + 10),
  };
}

const palette: Palette = {
  dark: false,
  dense: [0, 0, 0],
  keyword: [0, 0, 0],
  fused: [0, 0, 0],
  supported: [0, 0, 0],
  partial: [0, 0, 0],
  unsupported: [0, 0, 0],
  faint: [0.8, 0.8, 0.8],
  clusters: [[0.1, 0.1, 0.1]],
};

function corpusOf(points: Parameters<typeof projection>[0], uris: string[]) {
  return buildCorpus(projection(points), {
    documents: uris.map((uri, i) => ({ title: `doc ${i}`, uri })),
    clusters: [0, 1, 2, 3].map((id) => ({ id, label: `topic ${id}` })),
  });
}

const book = corpusOf(
  Array.from({ length: 120 }, (_, i) => ({ doc: 0, cluster: Math.floor(i / 30), start: (119 - i) * 100 })),
  ["/books/guide.md"],
);

const repo = corpusOf(
  Array.from({ length: 60 }, (_, i) => ({ doc: i % 12, cluster: i % 4, start: i * 10 })),
  Array.from({ length: 12 }, (_, d) => `/src/${d < 6 ? "server" : "client"}/mod${d}.rs`),
);

describe("corpus", () => {
  it("orders chunks by document then offset", () => {
    const { order, offsets } = readingOrder([1, 0, 1, 0], [5, 9, 1, 2]);
    expect([...order]).toEqual([3, 1, 2, 0]);
    expect([...offsets]).toEqual([0, 2, 4]);
  });

  it("groups uris by their source", () => {
    expect(sourceKey("https://doc.rust-lang.org/book/ch01.html")).toBe("doc.rust-lang.org/book");
    expect(sourceKey("C:\\repo\\src\\api\\routes.rs")).toBe("src/api");
    expect(sourceKey("notes.md")).toBe("·");
    expect(groupSources(["/a/b/x.md", "/a/b/y.md", "/a/c/z.md"]).ofDocument).toEqual(Uint16Array.from([0, 0, 1]));
  });

  it("tells a book, a repo, papers and a library apart", () => {
    expect(profileCorpus([400], ["/b/book.md"], 1).shape).toBe("book");
    expect(profileCorpus([10, 10, 10], ["a.rs", "b.rs", "c.md"], 1).shape).toBe("repo");
    expect(profileCorpus([10, 12, 9, 11], ["a.pdf", "b.pdf", "c.md", "d.md"], 1).shape).toBe("papers");
    expect(profileCorpus(new Array(80).fill(5), new Array(80).fill("x.md"), 1).shape).toBe("library");
    expect(book.profile.shape).toBe("book");
    expect(repo.profile.shape).toBe("repo");
  });
});

describe("layouts", () => {
  it("leaves the raw embedding untouched at zero spacing", () => {
    expect(clusterLayout(repo, 0).positions).toEqual(repo.positions);
  });

  it("pulls clusters apart as spacing grows", () => {
    const spread = (s: number) => {
      const groups = clusterLayout(repo, s).groups;
      let nearest = Infinity;
      for (const a of groups) for (const b of groups) if (a !== b) nearest = Math.min(nearest, Math.hypot(a.centre[0] - b.centre[0], a.centre[1] - b.centre[1], a.centre[2] - b.centre[2]));
      return nearest;
    };
    expect(spread(1)).toBeGreaterThan(spread(0));
  });

  it("winds a book into one coil that rises in reading order", () => {
    const { positions, groups } = orderLayout(book, 0.5);
    const first = book.reading.order[0]!;
    const last = book.reading.order[book.count - 1]!;
    expect(positions[first * 3 + 1]!).toBeLessThan(positions[last * 3 + 1]!);
    expect(groups.map((g) => g.label).sort()).toEqual(["topic 0", "topic 1", "topic 2", "topic 3"]);
  });

  it("raises one strand per document for a repo", () => {
    const { groups, positions } = orderLayout(repo, 0.5);
    expect(groups).toHaveLength(12);
    expect(positions.every(Number.isFinite)).toBe(true);
  });

  it("gathers a repo into one mound per source", () => {
    const { groups } = sourceLayout(repo, 0.5);
    expect(groups.map((g) => g.label).sort()).toEqual(["src/client", "src/server"]);
    expect(groups.reduce((n, g) => n + g.weight, 0)).toBe(repo.count);
  });

  it("puts cited chunks nearest the question and draws only present tiers", () => {
    const hit = (id: string, extra: Partial<Hit>) => ({ chunk: { id }, in_context: false, rerank_score: null, ...extra }) as Hit;
    const located = [
      { hit: hit("a", { in_context: true }), index: 3 },
      { hit: hit("b", {}), index: 7 },
    ];
    const tiers = relevanceTiers(repo.count, located, new Set(["a"]));
    expect(tiers[3]).toBe(TIER.cited);
    expect(tiers[7]).toBe(TIER.retrieved);
    const { positions, rings } = relevanceLayout(repo, tiers, [0, 0, 0], 0.5);
    const radius = (i: number) => Math.hypot(positions[i * 3]!, positions[i * 3 + 1]!, positions[i * 3 + 2]!);
    expect(radius(3)).toBeLessThan(radius(7));
    expect(radius(7)).toBeLessThan(radius(0));
    expect(rings.map((r) => r.label)).toEqual(["retrieved", "cited"]);
  });

  it("collects the chunks behind cited tags", () => {
    const sources = [
      { tag: "S1", chunk_ids: ["a", "b"] },
      { tag: "S2", chunk_ids: ["c"] },
    ];
    expect([...citedChunks([{ cited: ["S1"] }, { cited: [] }], sources)]).toEqual(["a", "b"]);
  });

  it("keeps every arranged layout inside the framed sphere", () => {
    for (const corpus of [book, repo])
      for (const kind of ["order", "source"] as const) {
        const { positions } = layoutCorpus(corpus, { kind, spacing: 1, tiers: null, anchor: null });
        for (let i = 0; i < corpus.count; i++) expect(Math.hypot(positions[i * 3]!, positions[i * 3 + 1]!, positions[i * 3 + 2]!)).toBeLessThanOrEqual(1.0001);
      }
  });

  it("falls back to clusters without a question", () => {
    const layout = layoutCorpus(repo, { kind: "relevance", spacing: 0.5, tiers: null, anchor: null });
    expect(layout.groups[0]?.region).not.toBeNull();
  });
});

describe("detail", () => {
  it("keeps every point under budget and aggregates above it", () => {
    const positions = new Float32Array(3000).map(() => Math.random() * 2 - 1);
    expect(detailWeights(positions, 5000).every((w) => w === 1)).toBe(true);
    const weights = detailWeights(positions, 200);
    const kept = weights.filter((w) => w > 0).length;
    expect(kept).toBeLessThanOrEqual(200);
    expect(kept).toBeGreaterThan(50);
    expect(weights.reduce((a, b) => a + b, 0)).toBe(1000);
  });

  it("hides culled points but never hits", () => {
    const styling = { colors: new Float32Array(9), sizes: Float32Array.from([1, 1, 1]), alphas: Float32Array.from([0.5, 1, 0.5]), shapes: new Float32Array(3) };
    applyDetail(styling, Float32Array.from([0, 0, 4]));
    expect([...styling.alphas]).toEqual([0, 1, 0.5]);
    expect(styling.sizes[2]).toBeCloseTo(1.7);
  });

  it("shades points along their document in order mode", () => {
    const out = tints("order", book, palette, null)!;
    const first = book.reading.order[0]!;
    const last = book.reading.order[book.count - 1]!;
    expect(out[first * 3]!).toBeGreaterThan(out[last * 3]!);
    expect(tints("cluster", book, palette, null)).toBeNull();
  });
});

describe("prefs", () => {
  it("defaults by corpus shape", () => {
    expect(defaultPrefs(book.profile).layout).toBe("order");
    expect(defaultPrefs(repo.profile).layout).toBe("source");
  });

  it("keeps valid stored fields and drops the rest", () => {
    const fallback = defaultPrefs(repo.profile);
    expect(parsePrefs({ layout: "clusters", spacing: 4, labels: "all", detail: null }, fallback)).toEqual({ ...fallback, layout: "clusters", labels: "all" });
    expect(parsePrefs("nonsense", fallback)).toBe(fallback);
  });

  it("caps the automatic budget", () => {
    expect(detailBudget(null, 20000)).toBe(6000);
    expect(detailBudget(null, 300)).toBe(300);
    expect(detailBudget(0.25, 400)).toBe(100);
  });
});

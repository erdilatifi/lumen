import math
from collections import defaultdict
from collections.abc import Iterable, Sequence
from dataclasses import dataclass


@dataclass(frozen=True)
class Span:
    document_id: str
    start: int
    end: int

    @property
    def length(self) -> int:
        return max(0, self.end - self.start)


def merge(spans: Iterable[Span]) -> dict[str, list[tuple[int, int]]]:
    by_doc: dict[str, list[tuple[int, int]]] = defaultdict(list)
    for s in sorted(spans, key=lambda s: (s.document_id, s.start)):
        ranges = by_doc[s.document_id]
        if ranges and s.start <= ranges[-1][1]:
            ranges[-1] = (ranges[-1][0], max(ranges[-1][1], s.end))
        elif s.end > s.start:
            ranges.append((s.start, s.end))
    return dict(by_doc)


def total(ranges: dict[str, list[tuple[int, int]]]) -> int:
    return sum(e - s for rs in ranges.values() for s, e in rs)


def intersection(a: dict[str, list[tuple[int, int]]], b: dict[str, list[tuple[int, int]]]) -> int:
    covered = 0
    for doc, ra in a.items():
        rb = b.get(doc, [])
        i = j = 0
        while i < len(ra) and j < len(rb):
            lo, hi = max(ra[i][0], rb[j][0]), min(ra[i][1], rb[j][1])
            covered += max(0, hi - lo)
            if ra[i][1] < rb[j][1]:
                i += 1
            else:
                j += 1
    return covered


def recall(gold: Sequence[Span], context: Sequence[Span]) -> float:
    g = merge(gold)
    size = total(g)
    return intersection(g, merge(context)) / size if size else 0.0


def precision(gold: Sequence[Span], ranked: Sequence[Span]) -> float:
    g = merge(gold)
    hits = 0
    score = 0.0
    for rank, passage in enumerate(ranked, start=1):
        if intersection(g, merge([passage])):
            hits += 1
            score += hits / rank
    return score / hits if hits else 0.0


def reciprocal_rank(gold: Sequence[Span], ranked: Sequence[Span]) -> float:
    g = merge(gold)
    for rank, hit in enumerate(ranked, start=1):
        if intersection(g, merge([hit])):
            return 1.0 / rank
    return 0.0


def ndcg(gold: Sequence[Span], ranked: Sequence[Span], k: int = 10) -> float:
    g = merge(gold)
    size = total(g)
    if not size:
        return 0.0
    seen: list[Span] = []
    dcg = 0.0
    for rank, hit in enumerate(ranked[:k], start=1):
        before = intersection(g, merge(seen))
        seen.append(hit)
        gain = (intersection(g, merge(seen)) - before) / size
        dcg += gain / math.log2(rank + 1)
    return dcg

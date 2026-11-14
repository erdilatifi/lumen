from collections import defaultdict
from collections.abc import Sequence
from typing import Any


def overlap(a: tuple[int, int], b: tuple[int, int]) -> int:
    return max(0, min(a[1], b[1]) - max(a[0], b[0]))


def pairs(cases: Sequence[dict[str, Any]], chunks: Sequence[dict[str, Any]]) -> list[dict[str, Any]]:
    by_document: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for c in chunks:
        by_document[c["document_id"]].append(c)
    out = []
    for case in cases:
        if not case["gold_spans"]:
            continue
        gold = case["gold_spans"][0]
        span = (gold["start"], gold["end"])
        candidates = by_document.get(gold["document_id"], [])
        best = max(candidates, key=lambda c: overlap(span, (c["start"], c["end"])), default=None)
        if best is None or overlap(span, (best["start"], best["end"])) == 0:
            continue
        out.append(
            {
                "question": case["question"],
                "positive": best["text"],
                "positive_id": best["id"],
                "document_id": gold["document_id"],
                "split": case["split"],
                "kind": case["kind"],
                "source": case["source"],
            }
        )
    return out

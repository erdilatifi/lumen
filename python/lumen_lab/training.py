import random
import re
from collections import Counter, defaultdict
from collections.abc import Collection, Mapping, Sequence
from typing import Any

from lumen_lab.claims import sentences
from lumen_lab.testset import split_of

MARKUP = re.compile(r"[`*]")
HEADING = re.compile(r"^#{1,6}\s+(.+)$", re.MULTILINE)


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


def headings(chunk: dict[str, Any]) -> list[str]:
    return [m.group(1).strip() for m in HEADING.finditer(chunk["text"])]


def without(text: str, sentence: str) -> str | None:
    found = re.search(r"\s+".join(re.escape(w) for w in sentence.split()), text)
    if not found:
        return None
    rest = (text[: found.start()] + text[found.end() :]).strip()
    return rest if len(rest.split()) >= 20 else None


def self_supervised(
    chunks: Sequence[dict[str, Any]],
    uris: Mapping[str, str],
    splits: Collection[str] = ("train",),
    seed: int = 7,
) -> list[dict[str, Any]]:
    rng = random.Random(seed)
    selected = sorted(
        (c for c in chunks if split_of(uris[c["document_id"]]) in splits), key=lambda c: (c["document_id"], c["start"])
    )
    documents_per_heading = Counter(h for h, _ in {(h, c["document_id"]) for c in selected for h in headings(c)})
    seen: set[tuple[str, str]] = set()
    out = []
    for c in selected:
        for heading in headings(c):
            key = (c["document_id"], heading)
            question = MARKUP.sub("", heading)
            if len(question.split()) >= 2 and documents_per_heading[heading] == 1 and key not in seen:
                seen.add(key)
                out.append(row(question, c["text"], c, "heading"))
        options = sentences(c["text"])
        if options:
            sentence = rng.choice(options)
            rest = without(c["text"], sentence)
            if rest:
                out.append(row(sentence, rest, c, "cloze"))
    return out


def row(question: str, positive: str, chunk: dict[str, Any], kind: str) -> dict[str, Any]:
    return {
        "question": question,
        "positive": positive,
        "positive_id": chunk["id"],
        "document_id": chunk["document_id"],
        "split": "train",
        "kind": kind,
        "source": "self-supervised",
    }

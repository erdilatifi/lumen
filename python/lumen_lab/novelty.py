import json
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab import encoders, spans
from lumen_lab.client import Lumen

Ranges = dict[str, list[tuple[int, int]]]

CHANNELS: dict[str, dict[str, bool]] = {
    "bm25": {"dense": False, "keyword": True},
    "dense": {"dense": True, "keyword": False},
}
TOP_K = 20


def overlap(a: Ranges, b: Ranges) -> Ranges:
    out: Ranges = {}
    for doc, ra in a.items():
        rb = b.get(doc, [])
        found = []
        i = j = 0
        while i < len(ra) and j < len(rb):
            lo, hi = max(ra[i][0], rb[j][0]), min(ra[i][1], rb[j][1])
            if hi > lo:
                found.append((lo, hi))
            if ra[i][1] < rb[j][1]:
                i += 1
            else:
                j += 1
        if found:
            out[doc] = found
    return out


def union(parts: Sequence[Ranges]) -> Ranges:
    return spans.merge(spans.Span(doc, s, e) for part in parts for doc, rs in part.items() for s, e in rs)


def contribution(gold: Ranges, retrieved: Mapping[str, Ranges]) -> dict[str, dict[str, int]]:
    out = {}
    for name, mine in retrieved.items():
        others = union([r for other, r in retrieved.items() if other != name])
        found = overlap(gold, mine)
        out[name] = {
            "gold": spans.total(gold),
            "gold_chars": spans.total(found),
            "unique_gold_chars": spans.total(found) - spans.total(overlap(found, others)),
            "retrieved_chars": spans.total(mine),
            "redundant_chars": spans.total(overlap(mine, others)),
        }
    return out


def ranges(hits: Sequence[Mapping[str, Any]]) -> Ranges:
    return spans.merge(spans.Span(h["document_id"], int(h["start"]), int(h["end"])) for h in hits)


def server_channels(client: Lumen, collection: str, question: str) -> tuple[dict[str, Ranges], str | None]:
    retrieved = {}
    index_id = None
    for name, flags in CHANNELS.items():
        body = {"collection": collection, "query": question, "k": TOP_K, "rerank": False, **flags}
        hits = client.post("/v1/retrieve", body)["hits"]
        index_id = index_id or next((h["chunk"]["index_id"] for h in hits), None)
        retrieved[name] = ranges([h["chunk"] for h in hits])
    return retrieved, index_id


def encoder_hits(
    client: Lumen, index_id: str, name: str, questions: list[str], cache: Path
) -> list[list[dict[str, Any]]]:
    if cache.exists():
        stored: list[list[dict[str, Any]]] = json.loads(cache.read_text(encoding="utf-8"))
        if len(stored) == len(questions):
            return stored
    found = encoders.top_hits(
        client, index_id, encoders.BUILDERS[name](), questions, TOP_K, lambda n: print(f"\r{name}: {n} chunks", end="")
    )
    print()
    cache.parent.mkdir(parents=True, exist_ok=True)
    cache.write_text(json.dumps(found), encoding="utf-8")
    return found


def probe(
    client: Lumen,
    collection: str,
    set_name: str,
    cases: list[dict[str, Any]],
    out: Path,
    progress: Callable[[int, int], None] = lambda done, total: None,
    extra: Sequence[str] = (),
) -> list[dict[str, Any]]:
    answerable = [c for c in cases if c.get("gold_spans")]
    retrieved = []
    index_id = None
    for i, case in enumerate(answerable):
        channels, seen = server_channels(client, collection, case["question"])
        retrieved.append(channels)
        index_id = index_id or seen
        progress(i + 1, len(answerable))
    if extra and index_id:
        questions = [c["question"] for c in answerable]
        for name in extra:
            hits = encoder_hits(client, index_id, name, questions, out.parent / f"{set_name}-{name}-hits.json")
            for channels, found in zip(retrieved, hits, strict=True):
                channels[name] = ranges(found)
    rows = [
        {"case_id": case["id"], "channel": c, **v}
        for case, channels in zip(answerable, retrieved, strict=True)
        for c, v in contribution(ranges(case["gold_spans"]), channels).items()
    ]
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("".join(json.dumps(r) + "\n" for r in rows), encoding="utf-8")
    return rows


def table(groups: Mapping[str, list[dict[str, Any]]]) -> str:
    lines = [
        "| Set | Channel | Questions | Gold chars covered | Unique gold chars | Questions with unique gold"
        " | Redundancy |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for name, rows in groups.items():
        for channel in dict.fromkeys(r["channel"] for r in rows):
            mine = [r for r in rows if r["channel"] == channel]
            if not mine:
                continue
            gold = sum(r["gold"] for r in mine) or 1
            retrieved = sum(r["retrieved_chars"] for r in mine) or 1
            covered = sum(r["gold_chars"] for r in mine) / gold
            unique = sum(r["unique_gold_chars"] for r in mine) / gold
            questions = sum(r["unique_gold_chars"] > 0 for r in mine) / len(mine)
            redundancy = sum(r["redundant_chars"] for r in mine) / retrieved
            cells = [str(len(mine)), f"{covered:.1%}", f"{unique:.1%}", f"{questions:.1%}", f"{redundancy:.1%}"]
            lines.append(f"| {name} | {channel} | " + " | ".join(cells) + " |")
    return "\n".join(lines)

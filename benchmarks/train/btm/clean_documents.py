import json
from collections import Counter
from collections.abc import Iterable
from pathlib import Path
from typing import Any

import llama
import generate
import generate_documents
import documents
import overlap

RUN = 13
SMALLEST = 25000
LEAST_SHARE = 0.3


def read(path: Path) -> list[dict[str, Any]]:
    return [json.loads(x) for x in path.read_text(encoding="utf-8").splitlines()]


def runs(text: str) -> Iterable[tuple[str, ...]]:
    words = overlap.words(text)
    return (tuple(words[i : i + RUN]) for i in range(len(words) - RUN + 1))


def row(item: dict[str, Any], sentences: list[str]) -> dict[str, Any]:
    present = [i for i in range(len(sentences)) if i not in item["removed"]]
    if item["kind"] == "deletion":
        focus = [min(range(len(present)), key=lambda k: abs(present[k] - item["removed"][0]))]
    elif item["evidence"] is not None:
        focus = [present.index(i) for i in item["evidence"]]
    elif item["label"] == 0:
        focus = generate_documents.nearest(item["claim"], sentences)
    else:
        focus = None
    kept = {k: item[k] for k in ("group", "chain", "source", "kind", "claim", "label", "judges")}
    text = [sentences[i] for i in present]
    return {**kept, "sentences": text, "focus": focus, "premise": " ".join(text)}


def unseen(rows: list[dict[str, Any]], claims: set[tuple[str, ...]], banned: set[tuple[str, ...]]) -> list[dict[str, Any]]:
    return [r for r in rows if tuple(overlap.words(r["claim"])) not in claims and not any(g in banned for g in runs(r["claim"]))]


def once(rows: list[dict[str, Any]]) -> list[dict[str, Any]]:
    seen: set[tuple[str, str]] = set()
    out = []
    for r in rows:
        key = (r["premise"], " ".join(overlap.words(r["claim"])))
        if key not in seen:
            seen.add(key)
            out.append(r)
    return out


def main() -> None:
    import pandas

    records = read(next(documents.INPUT.rglob("documents.jsonl")))
    items = [i for path in sorted(documents.INPUT.rglob("document-items-*.jsonl")) for i in read(path)]
    rows = [row(i, records[i["at"]]["windows"][i["window"]]) for i in items]
    frame = pandas.concat(pandas.read_parquet(p) for p in sorted(documents.INPUT.rglob("aggrefact-text-*.parquet")))
    claims = {tuple(overlap.words(c)) for c in frame["claim"]}
    banned = {g for text in frame["doc"] for g in runs(text)}
    kept = unseen(once(rows), claims, banned)
    print("items", len(rows), "after the benchmark check", len(kept), flush=True)
    kept = overlap.apart(kept, overlap.floor_rows())
    share = sum(r["label"] for r in kept) / len(kept)
    (documents.OUT / "document-rows.jsonl").write_text("".join(json.dumps(r) + "\n" for r in kept), encoding="utf-8")
    meta = {"generated": len(rows), "kept": len(kept), "supported_share": round(share, 3),
            "families": dict(Counter(f"{r['kind']} {r['label']}" for r in kept)),
            "sources": dict(Counter(r["source"] for r in kept)),
            "large_enough": len(kept) >= SMALLEST and LEAST_SHARE <= share <= 1 - LEAST_SHARE}
    (documents.OUT / "document-rows-meta.json").write_text(json.dumps(meta, indent=2), encoding="utf-8")
    print(json.dumps(meta), flush=True)


if __name__ == "__main__":
    main()

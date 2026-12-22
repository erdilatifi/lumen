import argparse
import hashlib
import json
import random
from collections import Counter
from collections.abc import Iterable, Sequence
from pathlib import Path
from typing import Any

import httpx

from lumen_lab import testset
from lumen_lab.client import Lumen
from lumen_lab.llm import Llm, Provider
from lumen_lab.repair.stats import SEED

NEW = ("cargo", "uv", "kubernetes")
TOTAL = 2000
PRACTICE = 200
OUT_OF_SCOPE = (("rust", 23), ("rmcp", 22))
ATTEMPTS = 450
FEWEST_PRACTICE = 150
STATED_BELOW = 1500
OWN_WORD = 5
FILES = ("questions-practice.jsonl", "questions-n.jsonl", "questions-o.jsonl")
MANIFEST = "questions-manifest.json"


def shares(total: int, among: int) -> list[int]:
    return [total // among + (at < total % among) for at in range(among)]


def relative(uri: str, collection: str) -> str:
    parts = uri.replace("\\", "/")
    marker = f"/corpora/{collection}/"
    return parts.split(marker, 1)[1] if marker in parts else parts


def part(docs: Sequence[testset.Doc], collection: str) -> tuple[list[testset.Doc], list[testset.Doc]]:
    ordered = sorted(docs, key=lambda d: hashlib.sha256(relative(d.uri, collection).encode()).hexdigest())
    practice = (len(ordered) + 9) // 10
    return ordered[:practice], ordered[practice:]


def rows_of(
    cases: Iterable[testset.Case], docs: Sequence[testset.Doc], collection: str, group: str, start: int
) -> list[dict[str, Any]]:
    paths = {d.id: relative(d.uri, collection) for d in docs}
    return [
        {
            "id": f"{group.lower()}-{collection}-{at:04d}",
            "collection": collection,
            "set": group,
            "kind": case.kind,
            "question": case.question,
            "sources": [
                {"path": paths[s["document_id"]], "start": s["start"], "end": s["end"]} for s in case.gold_spans
            ],
        }
        for at, case in enumerate(cases, start)
    ]


def generate(
    llm: Llm, pools: dict[str, list[testset.Doc]], total: int, group: str, avoid: list[str]
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    wanted = dict(zip(pools, shares(total, len(pools)), strict=True))
    made: dict[str, list[dict[str, Any]]] = {name: [] for name in pools}
    rejected: Counter[str] = Counter()

    def write(collection: str, count: int) -> int:
        cases, lost = testset.llm_cases(pools[collection], llm, count, seed=SEED, avoid=avoid)
        rows = rows_of(cases[:count], pools[collection], collection, group, len(made[collection]))
        made[collection] += rows
        avoid.extend(r["question"] for r in rows)
        rejected.update(lost)
        return len(rows)

    full = [name for name, count in wanted.items() if write(name, count) == count]
    for name in full:
        short = total - sum(len(rows) for rows in made.values())
        if short > 0:
            write(name, short)
    yields = {name: len(rows) for name, rows in made.items()}
    return [r for name in pools for r in made[name]], {"written": yields, "rejected": dict(sorted(rejected.items()))}


def words(text: str) -> set[str]:
    return {m.group().lower() for m in testset.WORD.finditer(text)}


def refused(llm: Llm, question: str, passages: list[testset.Passage]) -> bool:
    if not passages:
        return False
    try:
        reply = testset.check_reply(llm, question, passages)
    except (ValueError, KeyError, TypeError, httpx.HTTPError):
        return False
    return isinstance(reply, dict) and reply.get("answered") is False


def out_of_scope(
    llm: Llm, pages: Sequence[testset.Doc], targets: dict[str, list[testset.Doc]], avoid: list[str]
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    pool = [(d, s) for d in pages for s, _ in testset.candidates(d)]
    random.Random(SEED).shuffle(pool)
    out: list[dict[str, Any]] = []
    report: dict[str, Any] = {}
    for target, wanted in OUT_OF_SCOPE:
        found = testset.index(targets[target])
        covered = set().union(*(words(d.text) for d in targets[target]))
        made, attempts = 0, 0
        dropped = {"writer": 0, "own_word": 0, "answer_check": 0}
        while made < wanted and attempts < ATTEMPTS and pool:
            doc, start = pool.pop()
            attempts += 1
            lo, text = testset.passage(doc, start)
            try:
                reply = testset.ask(llm, "factual", [(doc, lo, text)])
                question = str(reply["question"]).strip()
                quotes = [str(q) for q in reply.get("quotes", [])]
            except (ValueError, KeyError, TypeError):
                dropped["writer"] += 1
                continue
            spans = [testset.span(doc, *at) for q in quotes if (at := testset.locate(doc, q, lo))]
            gold = " ".join(doc.text[s["start"] : s["end"]] for s in spans)
            if not spans or testset.overlap(question, gold) >= 0.9 or testset.near_duplicate(question, avoid):
                dropped["writer"] += 1
                continue
            own = {w for w in words(question) if len(w) >= OWN_WORD} & words(doc.text)
            if not own - covered:
                dropped["own_word"] += 1
                continue
            if not refused(llm, question, testset.nearest(found, question)):
                dropped["answer_check"] += 1
                continue
            path = relative(doc.uri, "kubernetes")
            out.append(
                {
                    "id": f"o-{target}-{made:04d}",
                    "collection": target,
                    "set": "O",
                    "kind": "factual",
                    "question": question,
                    "sources": [{"path": path, "start": s["start"], "end": s["end"]} for s in spans],
                }
            )
            avoid.append(question)
            made += 1
        report[target] = {"written": made, "attempts": attempts, "dropped": dropped}
    return out, report


def write(llm: Llm, docs: dict[str, list[testset.Doc]], known: Sequence[dict[str, Any]], out: Path) -> dict[str, Any]:
    existing = [name for name in (*FILES, MANIFEST) if (out / name).exists()]
    if existing:
        raise FileExistsError(f"questions are written once; {existing[0]} exists")
    parts = {name: part(docs[name], name) for name in NEW}
    avoid = [r["question"] for r in known]
    practice, practice_report = generate(llm, {n: parts[n][0] for n in NEW}, PRACTICE, "P", avoid)
    new, new_report = generate(llm, {n: parts[n][1] for n in NEW}, TOTAL, "N", avoid)
    targets = {target: docs[target] for target, _ in OUT_OF_SCOPE}
    outside, outside_report = out_of_scope(llm, parts["kubernetes"][1], targets, avoid)
    out.mkdir(parents=True, exist_ok=True)
    hashes = {}
    for name, rows in zip(FILES, (practice, new, outside), strict=True):
        text = "".join(json.dumps(r, ensure_ascii=False, sort_keys=True) + "\n" for r in rows)
        (out / name).write_text(text, encoding="utf-8", newline="\n")
        hashes[name] = hashlib.sha256(text.encode("utf-8")).hexdigest()
    manifest = {
        "seed": SEED,
        "practice": practice_report,
        "n": new_report,
        "o": outside_report,
        "counts": {"practice": len(practice), "n": len(new), "o": len(outside)},
        "too_few_to_start": len(practice) < FEWEST_PRACTICE,
        "fewer_than_planned": len(new) < STATED_BELOW,
        "sha256": hashes,
    }
    (out / MANIFEST).write_text(json.dumps(manifest, indent=1) + "\n", encoding="utf-8", newline="\n")
    return manifest


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description="write and freeze the Stage 4 questions, once")
    parser.add_argument("--url", default="http://127.0.0.1:7878", help="a Lumen server with the five collections")
    parser.add_argument("--writer-url", required=True, help="llama-server base URL ending in /v1")
    parser.add_argument("--writer", required=True, help="model name sent to the writer")
    parser.add_argument("--known", required=True, type=Path, help="the exported known questions")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    from lumen_lab.cli import documents

    client = Lumen(args.url)
    docs = {name: documents(client, name) for name in (*NEW, *(t for t, _ in OUT_OF_SCOPE))}
    known = [json.loads(line) for line in args.known.read_text(encoding="utf-8").splitlines() if line.strip()]
    llm = Llm(Provider("writer", args.writer_url, args.writer, local=True), rpm=6000)
    print(json.dumps(write(llm, docs, known, args.out)["counts"]))


if __name__ == "__main__":
    main()

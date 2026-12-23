import argparse
import hashlib
import json
import random
import sys
import time
from collections import Counter
from collections.abc import Callable, Iterable, Sequence
from pathlib import Path
from typing import Any

import httpx

from lumen_lab import testset
from lumen_lab.client import Lumen
from lumen_lab.llm import Llm, Provider
from lumen_lab.repair import units
from lumen_lab.repair.stats import SEED

NEW = ("cargo", "uv", "kubernetes")
TOTAL = 2000
PRACTICE = 200
OUT_OF_SCOPE = (("rust", 23), ("rmcp", 22))
ATTEMPTS = 450
FEWEST_PRACTICE = 150
STATED_BELOW = 1500
OWN_WORD = 5
WRITER_TIMEOUT = 600.0
WRITER_TRIES = 2
TIMEOUTS_IN_A_ROW = 3
FILES = ("questions-practice.jsonl", "questions-n.jsonl", "questions-o.jsonl")
MANIFEST = "questions-manifest.json"


class TimedOut(ValueError):
    pass


class Writer(Llm):
    def __init__(self, provider: Provider, replies: Path) -> None:
        super().__init__(
            provider,
            rpm=6000,
            cache_dir=replies,
            timeout=WRITER_TIMEOUT,
            timeout_tries=WRITER_TRIES,
            every_reply=True,
        )
        self.timed_out = 0
        self.unsaved: list[Path] = []
        self.in_a_row = 0

    def chat(self, messages: list[dict[str, str]], temperature: float = 0.2, max_tokens: int = 600) -> str:
        saved = self._key(messages, temperature)
        if saved.exists() and json.loads(saved.read_text(encoding="utf-8")).get("timed_out"):
            self.timed_out += 1
            self.in_a_row += 1
            raise TimedOut("the writer gave no reply in time")
        try:
            content = super().chat(messages, temperature, max_tokens)
        except httpx.TimeoutException as error:
            self.timed_out += 1
            self.in_a_row += 1
            if self.in_a_row >= TIMEOUTS_IN_A_ROW:
                raise RuntimeError(
                    f"the writer gave no reply in time to {self.in_a_row} requests in a row; the run stops"
                ) from error
            self.unsaved.append(saved)
            raise TimedOut("the writer gave no reply in time") from error
        except httpx.TransportError as error:
            raise RuntimeError(f"the writer cannot be reached: {type(error).__name__}; the run stops") from error
        for path in self.unsaved:
            self._save(path, {"timed_out": True})
        self.unsaved.clear()
        self.in_a_row = 0
        return content


class Progress:
    def __init__(self, writer: Llm, total: int) -> None:
        self.writer = writer
        self.left = total
        self.start = self.last = time.monotonic()
        self.calls = writer.calls
        self.asked_seconds = 0.0
        self.asked = 0

    def __call__(self, group: str, collection: str, made: int, wanted: int) -> None:
        now = time.monotonic()
        self.left = max(0, self.left - 1)
        if self.writer.calls > self.calls:
            self.asked_seconds += now - self.last
            self.asked += 1
        self.calls, self.last = self.writer.calls, now
        line = f"{group} {collection}: {made}/{wanted} after {now - self.start:.0f} s"
        if self.asked:
            line += f", about {self.asked_seconds / self.asked * self.left / 3600:.1f} h left"
        print(line, file=sys.stderr, flush=True)


def silent(group: str, collection: str, made: int, wanted: int) -> None:
    pass


Report = Callable[[str, str, int, int], None]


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
    llm: Llm,
    pools: dict[str, list[testset.Doc]],
    total: int,
    group: str,
    avoid: list[str],
    progress: Report = silent,
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    wanted = dict(zip(pools, shares(total, len(pools)), strict=True))
    made: dict[str, list[dict[str, Any]]] = {name: [] for name in pools}
    rejected: Counter[str] = Counter()

    def write(collection: str, count: int) -> int:
        before = len(made[collection])
        cases, lost = testset.llm_cases(
            pools[collection],
            llm,
            count,
            seed=SEED,
            avoid=avoid,
            progress=lambda done: progress(group, collection, before + done, before + count),
        )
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
    llm: Llm,
    pages: Sequence[testset.Doc],
    targets: dict[str, list[testset.Doc]],
    avoid: list[str],
    progress: Report = silent,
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
            progress("O", target, made, wanted)
        report[target] = {"written": made, "attempts": attempts, "dropped": dropped}
    return out, report


def write(
    llm: Writer, docs: dict[str, list[testset.Doc]], known: Sequence[dict[str, Any]], out: Path
) -> dict[str, Any]:
    existing = [name for name in (*FILES, MANIFEST) if (out / name).exists()]
    if existing:
        raise FileExistsError(f"questions are written once; {existing[0]} exists")
    parts = {name: part(docs[name], name) for name in NEW}
    avoid = [r["question"] for r in known]
    progress = Progress(llm, PRACTICE + TOTAL + sum(wanted for _, wanted in OUT_OF_SCOPE))
    timed_out = [llm.timed_out]
    practice, practice_report = generate(llm, {n: parts[n][0] for n in NEW}, PRACTICE, "P", avoid, progress)
    timed_out.append(llm.timed_out)
    new, new_report = generate(llm, {n: parts[n][1] for n in NEW}, TOTAL, "N", avoid, progress)
    timed_out.append(llm.timed_out)
    targets = {target: docs[target] for target, _ in OUT_OF_SCOPE}
    outside, outside_report = out_of_scope(llm, parts["kubernetes"][1], targets, avoid, progress)
    timed_out.append(llm.timed_out)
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
        "timed_out": {name: timed_out[at + 1] - timed_out[at] for at, name in enumerate(("practice", "n", "o"))},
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
    parser.add_argument("--replies", required=True, type=Path, help="kept replies, to go on after a stop")
    args = parser.parse_args(argv)
    from lumen_lab.cli import documents

    client = Lumen(args.url)
    docs = {name: documents(client, name) for name in (*NEW, *(t for t, _ in OUT_OF_SCOPE))}
    known = units.read_lines(args.known)
    llm = Writer(Provider("writer", args.writer_url, args.writer, local=True), args.replies)
    print(json.dumps(write(llm, docs, known, args.out)["counts"]))


if __name__ == "__main__":
    main()

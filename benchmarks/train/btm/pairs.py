import json
import random
import re
import urllib.request
from collections import Counter
from typing import Any, Iterator

import documents
import student
import distil
import train_b2

SEED = 0
LIMIT = 220000
QUOTA = {"wikipedia": 14000, "wikinews": 6000, "gutenberg": 8000, "federal": 8000}
BOOK_WINDOWS = 8
EVAL_URL = "https://raw.githubusercontent.com/erdilatifi/lumen/c5b40d19d4bb5e811165309e506e625e9f2514a5/benchmarks/labels/"
EVAL_FILES = ("claims-construction", "claims-human", "claims-human-adjudicated", "claims-llm", "claims-swaps",
              "claims-swaps-v2")
NUMBER = re.compile(r"\b\d+\b")
NAME = re.compile(r"(?<=[a-z,] )[A-Z][a-z]{2,}\b")
VERB = re.compile(r"\b(is|are|was|were|has|have|had|will|can|may|shall)\b")


def number_swap(sentence: str, passage: str, rng: random.Random) -> str | None:
    found = list(NUMBER.finditer(sentence))
    if not found:
        return None
    match = rng.choice(found)
    used = set(NUMBER.findall(passage))
    value = int(match.group())
    options = [str(v) for v in range(max(0, value - 20), value + 21) if str(v) not in used]
    if not options:
        return None
    return sentence[: match.start()] + rng.choice(options) + sentence[match.end() :]


def name_swap(sentence: str, pool: list[str], rng: random.Random) -> str | None:
    found = list(NAME.finditer(sentence))
    if not found:
        return None
    match = rng.choice(found)
    options = sorted({n for n in pool if n != match.group() and n not in sentence})
    if not options:
        return None
    return sentence[: match.start()] + rng.choice(options) + sentence[match.end() :]


def negate(sentence: str) -> str | None:
    match = VERB.search(sentence)
    return f"{sentence[: match.end()]} not{sentence[match.end() :]}" if match else None


def splice(first: str, second: str) -> str:
    one, two = first.split(), second.split()
    return " ".join(one[: len(one) // 2] + two[len(two) // 2 :])


def of_window(window: list[str], others: list[str], rng: random.Random) -> Iterator[tuple[str, str, str]]:
    passage = " ".join(window)
    picks = rng.sample(range(len(window)), len(window))
    a, b, c, d = picks[:4]
    yield "present", passage, window[a]
    yield "held_out", " ".join(s for i, s in enumerate(window) if i != b), window[b]
    clause = window[c].split(", ")[0]
    if clause != window[c] and len(clause) >= 40:
        yield "clause", passage, clause.rstrip(".") + "."
    yield "splice", passage, splice(window[a], window[d])
    pool = NAME.findall(passage + " " + " ".join(others))
    for kind, edit in (
        ("number", lambda s: number_swap(s, passage, rng)),
        ("name", lambda s: name_swap(s, pool, rng)),
        ("negation", negate),
    ):
        for i in picks:
            changed = edit(window[i])
            if changed:
                yield kind, passage, changed
                break
    if others:
        yield "elsewhere", passage, rng.choice(others)


def strings(value: Any) -> Iterator[str]:
    if isinstance(value, str):
        yield value
    elif isinstance(value, (dict, list)):
        for inner in value.values() if isinstance(value, dict) else value:
            yield from strings(inner)


def eval_texts() -> list[str]:
    out = []
    for name in EVAL_FILES:
        with urllib.request.urlopen(f"{EVAL_URL}{name}.jsonl") as reply:
            for line in reply.read().decode("utf-8").splitlines():
                out += strings(json.loads(line))
    return out


def unseen(rows: list[dict[str, Any]], texts: list[str]) -> list[dict[str, Any]]:
    exact = {tuple(train_b2.words(t)) for t in texts}
    seen: set[tuple[str, ...]] = set()
    for text in texts:
        seen |= train_b2.shingles(train_b2.words(text))
    bad = set()
    for row in rows:
        claim, premise = train_b2.words(row["claim"]), train_b2.words(row["premise"])
        if tuple(claim) in exact or seen & (train_b2.shingles(claim) | train_b2.shingles(premise)):
            bad.add(row["group"])
    kept = [r for r in rows if r["group"] not in bad]
    print("eval overlap dropped", len(rows) - len(kept), "pairs in", len(bad), "groups of", len(rows), flush=True)
    return kept


def build(records: list[dict[str, Any]], seed: int = SEED) -> list[dict[str, Any]]:
    rows, seen = [], set()
    for at, record in enumerate(records):
        for w, window in enumerate(record["windows"]):
            if len(window) < 4:
                continue
            group = f"{at}-{w}"
            others = [s for i, other in enumerate(record["windows"]) if i != w for s in other]
            for kind, premise, claim in of_window(window, others, random.Random(f"{seed}-{group}")):
                if (premise, claim) in seen:
                    continue
                seen.add((premise, claim))
                rows.append({"group": group, "source": record["source"], "kind": kind,
                             "premise": premise, "claim": claim})
    random.Random(seed).shuffle(rows)
    return rows[:LIMIT]


def main() -> None:
    documents.QUOTA = QUOTA
    documents.BOOK_WINDOWS = BOOK_WINDOWS
    documents.main()
    path = documents.OUT / "documents.jsonl"
    records = [json.loads(x) for x in path.read_text(encoding="utf-8").splitlines()]
    path.unlink()
    rows = unseen(train_b2.apart(build(records), train_b2.floor_rows()), eval_texts())
    with (documents.OUT / "pairs.jsonl").open("w", encoding="utf-8") as handle:
        for row in rows:
            handle.write(json.dumps(row) + "\n")
    counts = dict(Counter(r["kind"] for r in rows))
    (documents.OUT / "pairs-meta.json").write_text(json.dumps({"pairs": len(rows), "kinds": counts}))
    print("pairs", len(rows), counts, flush=True)


if __name__ == "__main__":
    main()

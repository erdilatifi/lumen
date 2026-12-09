import argparse
import json
import random
import re
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

from negatives import content, delete_edge, swap_value

SEED = 0
CHAINS = 2
SENTENCE = re.compile(r"(?<=[.!?])\s+(?=[A-Z\"'`(])")
OPENERS = frozenset(
    "he she it they we you i this that these those his her its their such however but and also so then "
    "thus therefore meanwhile instead still yet there here both another other each following".split()
)
BOUND = re.compile(r"\b(under|below|less|fewer|within|up to|at most|no more|before|until|maximum)\b", re.IGNORECASE)
LOWERED = frozenset("the a an in on at for from by with as after when while although".split())


def usable(sentence: str) -> bool:
    first = re.match(r"\w+", sentence)
    return (
        first is not None
        and first.group().lower() not in OPENERS
        and sentence.endswith(".")
        and not any(mark in sentence for mark in '"“”:')
        and 40 <= len(sentence) <= 220
    )


def joined(sentences: list[str]) -> str:
    parts = [sentences[0][:-1]]
    for sentence in sentences[1:]:
        first = sentence.split()[0]
        body = sentence[0].lower() + sentence[1:] if first.lower() in LOWERED else sentence
        parts.append(body[:-1])
    return ", and ".join(parts) + "."


def chains(window: list[str], rng: random.Random) -> list[list[int]]:
    words = {i: {w for w in content(s) if len(w) > 3} for i, s in enumerate(window) if usable(s)}
    out: list[list[int]] = []
    starts = list(words)
    rng.shuffle(starts)
    for first in starts:
        chain = [first]
        want = rng.choice((2, 2, 3))
        while len(chain) < want:
            seen = set().union(*(words[i] for i in chain))
            linked = [i for i in words if i not in chain and words[i] & seen]
            if not linked:
                break
            chain.append(rng.choice(linked))
        ordered = sorted(chain)
        if len(chain) >= 2 and ordered not in out:
            out.append(ordered)
        if len(out) == CHAINS:
            break
    return out


def build(windows: list[dict[str, Any]], rng: random.Random) -> list[dict[str, Any]]:
    items: list[dict[str, Any]] = []
    group = 0
    for window in windows:
        sentences = SENTENCE.split(window["premise"])
        for chain in chains(sentences, rng):
            claim = joined([sentences[i] for i in chain])
            base = {"group": group, "source": window["source"], "document": window["document"]}
            items.append({**base, "kind": "positive", "claim": claim, "premise": window["premise"], "label": 1})
            kept = delete_edge(sentences, {rng.choice(chain)})
            if kept:
                items.append({**base, "kind": "deletion", "claim": claim, "premise": " ".join(kept), "label": 0})
            swapped = None if BOUND.search(claim) else swap_value(claim, sentences)
            if swapped:
                items.append({**base, "kind": "swap", "claim": swapped, "premise": window["premise"], "label": 0})
            group += 1
    return items


def main() -> None:
    parser = argparse.ArgumentParser(description="Build program-made claims over the windows of a generation run")
    parser.add_argument("--windows", required=True, help="items.jsonl of the generation run")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    rows = [json.loads(x) for x in Path(args.windows).read_text(encoding="utf-8").splitlines()]
    windows = {r["premise"]: r for r in rows if r["kind"] == "positive"}
    items = build(list(windows.values()), random.Random(SEED))
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("".join(json.dumps(i) + "\n" for i in items), encoding="utf-8")
    counts: dict[str, int] = {}
    for item in items:
        counts[item["kind"]] = counts.get(item["kind"], 0) + 1
    print("windows", len(windows), "items", len(items), counts)
    rng = random.Random(SEED)
    sample = rng.sample([i for i in items if i["label"] == 1], 100)
    sample += rng.sample([i for i in items if i["label"] == 0], 100)
    rng.shuffle(sample)
    with out.with_name("sample.txt").open("w", encoding="utf-8") as handle:
        for n, i in enumerate(sample):
            sentences = SENTENCE.split(i["premise"])
            words = content(i["claim"])
            near = sorted(range(len(sentences)), key=lambda k: -len(words & content(sentences[k])))[:3]
            evidence = " | ".join(sentences[k] for k in sorted(near))
            handle.write(f"#{n} L={i['label']} {i['kind']}\nC: {i['claim']}\nP: {evidence}\n\n")


if __name__ == "__main__":
    main()

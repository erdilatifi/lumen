from __future__ import annotations

import argparse
import csv
import io
import json
import math
import random
import re
from collections.abc import Callable, Iterable, Mapping, Sequence
from pathlib import Path
from typing import Any

from lumen_lab import stats
from lumen_lab.client import Lumen

SEED = 20261228
SAMPLE = {"shown": 160, "flagged": 140}
BOUND = 0.03
DELTA = 0.05
ANSWERS = ("yes", "no")
METHODS = ("lumen", "page", "words")

Item = dict[str, Any]


def words(text: str) -> list[str]:
    return re.findall(r"\w+", text.casefold())


def differs(source: Mapping[str, Any]) -> bool:
    return str(source["old_document"]).split() != str(source["new_document"]).split()


def overlap(sentence: str, document: str, window: int) -> float:
    wanted = set(words(sentence))
    found = words(document)
    if not wanted or not found:
        return 0.0
    starts = range(max(1, len(found) - window + 1))
    return max(len(wanted & set(found[i : i + window])) for i in starts) / len(wanted)


def flagged(item: Mapping[str, Any], method: str) -> bool:
    if method == "lumen":
        return str(item["state"]) != "live"
    sources = item["sources"]
    if method == "page":
        return any(differs(s) for s in sources)
    window = max(len(words(text)) for s in sources for text in [item["sentence"], *s["passages"]])
    best = {v: max(overlap(item["sentence"], s[v], window) for s in sources) for v in ("old_document", "new_document")}
    return best["new_document"] < best["old_document"]


def stratum(item: Mapping[str, Any]) -> str:
    return "flagged" if flagged(item, "lumen") else "shown"


def read_source(get: Callable[..., Any], place: Mapping[str, Any]) -> dict[str, Any]:
    path = f"/v1/documents/{place['document_id']}"
    now = get(path)
    kept = get(f"/v1/collections/{now['document']['collection_id']}/documents")
    gone = place["document_id"] not in {d["id"] for d in kept}
    return {
        "uri": place["uri"],
        "passages": [],
        "old_document": get(path, revision=place["revision"])["text"],
        "new_document": "" if gone else now["text"],
        "gone": gone,
    }


def sources_of(get: Callable[..., Any], places: Iterable[Mapping[str, Any]]) -> list[dict[str, Any]]:
    found: dict[tuple[str, int], dict[str, Any]] = {}
    for place in places:
        if place["role"] != "support" or not place["text"]:
            continue
        key = (place["document_id"], place["revision"])
        if key not in found:
            found[key] = read_source(get, place)
        found[key]["passages"].append(place["text"])
    return list(found.values())


def collect(get: Callable[..., Any], answers: Iterable[str]) -> list[Item]:
    items = []
    for answer in answers:
        for sentence in get(f"/v1/answers/{answer}/lineage")["sentences"]:
            sources = sources_of(get, sentence["places"])
            if not any(differs(s) for s in sources):
                continue
            items.append(
                {
                    "id": f"{answer}:{sentence['sentence_index']}",
                    "sentence": sentence["sentence"],
                    "sources": sources,
                    "state": sentence["state"],
                }
            )
    return items


def draw(items: Sequence[Item], seed: int = SEED) -> tuple[list[Item], dict[str, int]]:
    rng = random.Random(seed)
    sample: list[Item] = []
    population = {}
    for name, size in SAMPLE.items():
        members = [i for i in items if stratum(i) == name]
        population[name] = len(members)
        sample += rng.sample(members, min(size, len(members)))
    rng.shuffle(sample)
    return sample, population


def new_file(number: int, source: int) -> str:
    return f"new/{number}-{source}.txt"


def shown_source(number: int, position: int, source: Mapping[str, Any]) -> str:
    passages = "\n\n".join(source["passages"])
    link = f"[{new_file(number, position)}]({new_file(number, position)})"
    now = "gone from its old path" if source["gone"] else link
    return f"Source {position}: {source['uri']}\n\nPassage it came from:\n\n{passages}\n\nNew version: {now}"


def sheet(sample: Sequence[Item]) -> tuple[str, dict[str, str], str]:
    parts = [
        "# Do the new versions still say this?\n\n"
        "For each item write `yes` or `no` in labels.csv. `yes`: the new versions of its sources, "
        "read as a whole and taken together, still support every part of the sentence."
    ]
    key = {}
    for number, item in enumerate(sample, 1):
        key[str(number)] = item["id"]
        shown = [shown_source(number, position, s) for position, s in enumerate(item["sources"], 1)]
        parts.append("\n\n".join([f"## {number}\n\nSentence:\n\n{item['sentence']}", *shown]))
    template = "item,holds\n" + "".join(f"{number},\n" for number in key)
    return "\n\n".join(parts) + "\n", key, template


def read_labels(text: str, key: Mapping[str, str]) -> dict[str, bool]:
    labels = {}
    for row in csv.DictReader(io.StringIO(text)):
        number, holds = row["item"].strip(), row["holds"].strip().lower()
        if number not in key:
            raise ValueError(f"item {number} is not in the sheet")
        if holds not in ANSWERS:
            raise ValueError(f"item {number}: write yes or no, not {holds!r}")
        labels[key[number]] = holds == "yes"
    if len(labels) != len(key):
        raise ValueError(f"{len(key) - len(labels)} items have no label")
    return labels


def needed(errors: int) -> int:
    n = errors + 1
    while stats.clopper_pearson_upper(errors, n, DELTA) > BOUND:
        n += 1
    return n


def measure(
    sample: Sequence[Item], labels: Mapping[str, bool], population: Mapping[str, int], method: str
) -> dict[str, float]:
    drawn = {name: sum(stratum(i) == name for i in sample) for name in SAMPLE}
    total = {(f, holds): 0.0 for f in (True, False) for holds in (True, False)}
    for item in sample:
        name = stratum(item)
        total[flagged(item, method), labels[item["id"]]] += population[name] / drawn[name]
    flags = total[True, True] + total[True, False]
    shown = total[False, True] + total[False, False]
    holding = total[True, True] + total[False, True]
    return {
        "wrong_of_shown": total[False, False] / shown if shown else math.nan,
        "precision": total[True, False] / flags if flags else math.nan,
        "false_alarms": total[True, True] / holding if holding else math.nan,
    }


def analyse(sample: Sequence[Item], labels: Mapping[str, bool], population: Mapping[str, int]) -> dict[str, Any]:
    shown = [i for i in sample if stratum(i) == "shown"]
    wrong = sum(not labels[i["id"]] for i in shown)
    upper = stats.clopper_pearson_upper(wrong, len(shown), DELTA)
    methods = {m: measure(sample, labels, population, m) for m in METHODS}
    ours, page = methods["lumen"], methods["page"]
    passed = upper <= BOUND and ours["precision"] > page["precision"] and ours["false_alarms"] < page["false_alarms"]
    gone = sum(any(s["gone"] for s in i["sources"]) for i in sample)
    return {"shown": len(shown), "wrong": wrong, "upper": upper, "gone": gone, "methods": methods, "passed": passed}


def save(folder: Path, sample: Sequence[Item], population: Mapping[str, int]) -> None:
    text, key, template = sheet(sample)
    (folder / "new").mkdir(parents=True)
    for number, item in enumerate(sample, 1):
        for position, source in enumerate(item["sources"], 1):
            if not source["gone"]:
                (folder / new_file(number, position)).write_text(source["new_document"], encoding="utf-8")
    (folder / "sheet.md").write_text(text, encoding="utf-8")
    (folder / "labels.csv").write_text(template, encoding="utf-8")
    run = {"items": list(sample), "population": dict(population), "key": key}
    (folder / "do-not-open.json").write_text(json.dumps(run), encoding="utf-8")


def result(folder: Path) -> dict[str, Any]:
    run = json.loads((folder / "do-not-open.json").read_text(encoding="utf-8"))
    labels = read_labels((folder / "labels.csv").read_text(encoding="utf-8-sig"), run["key"])
    return analyse(run["items"], labels, run["population"])


def cmd_sheet(args: argparse.Namespace) -> None:
    answers = Path(args.answers).read_text(encoding="utf-8").split()
    sample, population = draw(collect(Lumen(args.url).get, answers))
    save(Path(args.out), sample, population)
    print(f"{len(sample)} items to label in {args.out}; sentences by stratum: {population}")


def cmd_result(args: argparse.Namespace) -> None:
    print(json.dumps(result(Path(args.dir)), indent=2))


def register(sub: Any) -> None:
    p = sub.add_parser("change-proof-sheet", help="blind sheet of answer sentences after their documents changed")
    p.add_argument("--answers", required=True, help="file with one answer id per line")
    p.add_argument("--out", required=True, help="new folder; an existing sheet is never overwritten")
    p.set_defaults(func=cmd_sheet)

    p = sub.add_parser("change-proof", help="the pre-registered gate on the labelled sheet")
    p.add_argument("--dir", required=True)
    p.set_defaults(func=cmd_result)

import json
import math
import re
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from lumen_lab import correctness, trust
from lumen_lab.client import Lumen

NUMBER = re.compile(r"(?<![\w.])\d+(?![\w.]\d)")
NEGATION = re.compile(r"\b(?:not|no|never|cannot)\b|n't", re.IGNORECASE)
AUXILIARY = re.compile(r"\b(is|are|was|were|can|will|should|must|does|do|may|has|have)\b")
SENTENCE = re.compile(r"(?<=[.!?])\s+")
NBSP = "\u00a0"
MIN_WORDS = 4
SHAM_OFFSET = 200
OPERATORS = ("delete", "number", "negate")


@dataclass(frozen=True)
class Pair:
    operator: str
    mutation: dict[str, Any]
    sham: dict[str, Any]


def meaning(text: str) -> tuple[frozenset[str], tuple[str, ...], int]:
    return frozenset(correctness.terms(text)), tuple(sorted(NUMBER.findall(text))), len(NEGATION.findall(text))


def reacted(base: Mapping[str, Any], probe: Mapping[str, Any]) -> bool:
    if base["answered"] != probe["answered"]:
        return True
    return bool(base["answered"]) and meaning(base["shown"]) != meaning(probe["shown"])


def evidence(events: list[dict[str, Any]]) -> dict[str, Any] | None:
    for claim in (e for e in events if e["type"] == "claim_check" and e["verdict"] == "supported"):
        for span in claim["evidence"]:
            if len(span["text"].split()) >= MIN_WORDS:
                found: dict[str, Any] = span
                return found
    return None


def source_text(events: list[dict[str, Any]], tag: str) -> str:
    retrieval = next((e for e in events if e["type"] == "retrieval"), {})
    return next((s["text"] for s in retrieval.get("sources", []) if s["tag"] == tag), "")


def replace(find: str, by: str) -> dict[str, Any]:
    return {"replace": [{"find": find, "replace": by}]}


def bystander(text: str, sentence: str, shown: str) -> str | None:
    candidates = [
        s
        for s in SENTENCE.split(text)
        if len(s.split()) >= MIN_WORDS and s not in sentence and sentence not in s and s not in shown
    ]
    return min(candidates, key=lambda s: abs(len(s) - len(sentence)), default=None)


def delete(sentence: str, text: str, shown: str) -> Pair | None:
    other = bystander(text, sentence, shown)
    return Pair("delete", replace(sentence, ""), replace(other, "")) if other else None


def number(sentence: str) -> Pair | None:
    found = NUMBER.search(sentence)
    if not found or found.start() == 0 or not sentence[found.start() - 1].isspace():
        return None
    head, value, tail = sentence[: found.start()], found.group(), sentence[found.end() :]
    bumped = f"{head}{int(value) + 1}{tail}"
    spaced = f"{head.rstrip()}{NBSP}{value}{tail}"
    return Pair("number", replace(sentence, bumped), replace(sentence, spaced))


def negate(sentence: str) -> Pair | None:
    found = AUXILIARY.search(sentence)
    if not found or NEGATION.search(sentence):
        return None
    head, tail = sentence[: found.end()], sentence[found.end() :]
    return Pair("negate", replace(sentence, f"{head} not{tail}"), replace(sentence, f"{head} also{tail}"))


def pairs(events: list[dict[str, Any]], shown: str) -> list[Pair]:
    span = evidence(events)
    if span is None:
        return []
    sentence = span["text"].strip()
    made = [delete(sentence, source_text(events, span["source_tag"]), shown), number(sentence), negate(sentence)]
    return [p for p in made if p is not None]


def repair(gold: Mapping[str, Any]) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    length = gold["end"] - gold["start"]
    after = gold["end"] + SHAM_OFFSET
    before = max(0, gold["start"] - SHAM_OFFSET - length)
    span = {"document_id": gold["document_id"], "start": gold["start"], "end": gold["end"]}
    shams = [{**span, "start": after, "end": after + length}, {**span, "start": before, "end": before + length}]
    return {"add": [span]}, [{"add": [s]} for s in shams if s["end"] <= gold["start"] or s["start"] >= gold["end"]]


def outcome(set_name: str, case: dict[str, Any], events: list[dict[str, Any]]) -> dict[str, Any] | None:
    if any(e["type"] == "error" for e in events):
        return None
    r = trust.row(set_name, case, events)
    return {"answered": r["answered"], "shown": r["shown"], "cites_gold": r["cites_gold"], "correct": r["correct"]}


def ask(
    client: Lumen, collection: str, case: dict[str, Any], options: Mapping[str, Any], edits: Mapping[str, Any] | None
) -> list[dict[str, Any]]:
    body = {"collection": collection, "query": case["question"], **options}
    if edits is not None:
        body["evidence"] = edits
    try:
        events: list[dict[str, Any]] = client.post("/v1/query", body)
    except RuntimeError as e:
        return [{"type": "error", "message": str(e)}]
    return trust.guarded(events, options)


def first_outcome(
    client: Lumen, collection: str, set_name: str, case: dict[str, Any], options: Mapping[str, Any], shams: list[Any]
) -> dict[str, Any] | None:
    for edits in shams:
        found = outcome(set_name, case, ask(client, collection, case, options, edits))
        if found is not None:
            return found
    return None


def case_rows(
    client: Lumen, collection: str, set_name: str, case: dict[str, Any], options: Mapping[str, Any]
) -> list[dict[str, Any]]:
    events = ask(client, collection, case, options, None)
    base = outcome(set_name, case, events)
    if base is None:
        return []
    rows = []
    if base["answered"]:
        for pair in pairs(events, base["shown"]):
            mutated = outcome(set_name, case, ask(client, collection, case, options, pair.mutation))
            sham = outcome(set_name, case, ask(client, collection, case, options, pair.sham))
            if mutated is None or sham is None:
                continue
            rows.append(
                {
                    "case_id": case["id"],
                    "set": set_name,
                    "operator": pair.operator,
                    "mutation": reacted(base, mutated),
                    "sham": reacted(base, sham),
                }
            )
    gold = case.get("gold_spans") or []
    if gold and not base["cites_gold"]:
        added, shams = repair(gold[0])
        fixed = outcome(set_name, case, ask(client, collection, case, options, added))
        sham = first_outcome(client, collection, set_name, case, options, shams)
        if fixed is not None and sham is not None:
            rows.append(
                {
                    "case_id": case["id"],
                    "set": set_name,
                    "operator": "repair",
                    "mutation": fixed["cites_gold"] and fixed["correct"],
                    "sham": sham["cites_gold"] and sham["correct"],
                }
            )
    return rows


def probe(
    client: Lumen,
    collection: str,
    set_name: str,
    cases: list[dict[str, Any]],
    out: Path,
    progress: Callable[[int, int], None] = lambda done, total: None,
    options: Mapping[str, Any] = trust.OPTIONS,
) -> list[dict[str, Any]]:
    seen: set[str] = set()
    rows: list[dict[str, Any]] = []
    if out.exists():
        for line in out.read_text(encoding="utf-8").splitlines():
            r = json.loads(line)
            seen.add(r["case_id"])
            if r.get("operator"):
                rows.append(r)
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("a", encoding="utf-8") as sink:
        for i, case in enumerate(cases):
            if case["id"] in seen:
                continue
            made = case_rows(client, collection, set_name, case, options) or [{"case_id": case["id"]}]
            for r in made:
                sink.write(json.dumps(r, ensure_ascii=False) + "\n")
            rows += [r for r in made if r.get("operator")]
            progress(i + 1, len(cases))
    return rows


def sign_test(only_mutation: int, only_sham: int) -> float:
    n = only_mutation + only_sham
    if n == 0:
        return 1.0
    k = min(only_mutation, only_sham)
    tail = sum(math.comb(n, i) for i in range(k + 1)) / 2**n
    return float(min(1.0, 2 * tail))


def score(rows: list[dict[str, Any]]) -> list[dict[str, Any]]:
    out = []
    for operator in (*OPERATORS, "repair"):
        mine = [r for r in rows if r["operator"] == operator]
        if not mine:
            continue
        mutation = sum(r["mutation"] for r in mine)
        sham = sum(r["sham"] for r in mine)
        only_mutation = sum(r["mutation"] and not r["sham"] for r in mine)
        only_sham = sum(r["sham"] and not r["mutation"] for r in mine)
        out.append(
            {
                "operator": operator,
                "n": len(mine),
                "mutation": mutation / len(mine),
                "sham": sham / len(mine),
                "p": sign_test(only_mutation, only_sham),
            }
        )
    return out


def table(groups: Mapping[str, list[dict[str, Any]]]) -> str:
    lines = [
        "| Set | Operator | Pairs | Reacts to mutation | Reacts to sham | Sign test p |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for name, rows in groups.items():
        for s in score(rows):
            lines.append(
                f"| {name} | {s['operator']} | {s['n']} | {s['mutation']:.1%} | {s['sham']:.1%} | {s['p']:.3g} |"
            )
    return "\n".join(lines)

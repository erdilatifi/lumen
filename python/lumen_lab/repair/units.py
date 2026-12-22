import json
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from lumen_lab.repair.arms import ARMS, Failure, settle

DROP = "drop"
REPAIR_ARMS = tuple(a for a in ARMS if a != DROP)


@dataclass(frozen=True)
class Unit:
    id: str
    question: str
    arm: str
    sentence: int
    asked: str
    text: str
    before: str | None
    after: str | None
    passages: tuple[tuple[str, str], ...]


def uid(question: str, arm: str, sentence: int) -> str:
    return f"{question}|{arm}|{sentence}"


def read_lines(path: Path) -> list[dict[str, Any]]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def read_failures(path: Path | None) -> list[Failure]:
    return [] if path is None else [Failure(**row) for row in read_lines(path)]


def repaired(record: dict[str, Any], budget_ms: float | None = None) -> list[dict[str, Any]]:
    return [
        r
        for r in record["repairs"]
        if r["outcome"] == "repaired" and (budget_ms is None or r["finished_ms"] <= budget_ms)
    ]


def released(record: dict[str, Any]) -> list[dict[str, Any]]:
    return [s for s in record["sentences"] if s["released"]]


def read_texts(shards: Sequence[Path]) -> dict[tuple[str, str], dict[str, Any]]:
    return {
        (row["arm"], row["question"]): row
        for shard in shards
        for arm in ARMS
        for row in read_lines(shard / f"texts-{arm}.jsonl")
    }


def _passages(tags: Sequence[str], sources: dict[str, str]) -> tuple[tuple[str, str], ...]:
    return tuple((t, sources[t]) for t in tags if t in sources)


def _sequence(record: dict[str, Any], texts: dict[str, Any]) -> list[tuple[int, str]]:
    shown = {s["sentence"]: texts["sentences"][str(s["sentence"])] for s in released(record)}
    shown |= {r["sentence"]: texts["repairs"][str(r["sentence"])] for r in repaired(record)}
    return sorted(shown.items())


def _around(sequence: Sequence[tuple[int, str]], sentence: int) -> tuple[str | None, str | None]:
    before = [t for i, t in sequence if i < sentence]
    after = [t for i, t in sequence if i > sentence]
    return (before[-1] if before else None), (after[0] if after else None)


def build(arms: dict[str, list[dict[str, Any]]], texts: dict[tuple[str, str], dict[str, Any]]) -> dict[str, Unit]:
    out: dict[str, Unit] = {}
    for arm, records in arms.items():
        for record in records:
            question = record["question"]
            said = texts[(arm, question)]
            sequence = _sequence(record, said)
            if arm == DROP:
                rows = [(s["sentence"], said["sentences"][str(s["sentence"])], s["cited"]) for s in record["sentences"]]
            else:
                rows = [(r["sentence"], said["repairs"][str(r["sentence"])], r["cited"]) for r in repaired(record)]
            for sentence, text, tags in rows:
                passages = _passages(tags, said["sources"])
                if not passages and arm == DROP:
                    passages = _passages(list(said["sources"]), said["sources"])
                before, after = _around(sequence, sentence)
                key = uid(question, arm, sentence)
                out[key] = Unit(key, question, arm, sentence, said["asked"], text, before, after, passages)
    return out


def load(
    shards: Sequence[Path], later: Sequence[Failure] = ()
) -> tuple[dict[str, Any], dict[str, list[dict[str, Any]]], dict[str, Unit]]:
    summary, arms = settle(shards, later)
    return summary, arms, ({} if summary["void"] else build(arms, read_texts(shards)))

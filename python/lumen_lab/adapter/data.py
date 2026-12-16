from __future__ import annotations

import json
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

MIN_LABELS = 500
MIN_PER_CLASS = 100


class DataError(Exception):
    pass


@dataclass(frozen=True)
class Example:
    premise: str
    claim: str
    label: float
    weight: float = 1.0


def parse(row: dict[str, object], line: int) -> Example:
    premise, claim = row.get("premise"), row.get("claim")
    if not isinstance(premise, str) or not premise or not isinstance(claim, str) or not claim:
        raise DataError(f"line {line}: premise and claim must be non-empty text")
    label = row.get("label", row.get("supported"))
    if isinstance(label, bool):
        label = 1.0 if label else 0.0
    weight = row.get("weight", 1.0)
    if not isinstance(label, (int, float)) or not 0.0 <= label <= 1.0:
        raise DataError(f"line {line}: label must be a number in [0, 1]")
    if not isinstance(weight, (int, float)) or not 0.0 <= weight <= 1.0:
        raise DataError(f"line {line}: weight must be a number in [0, 1]")
    return Example(premise, claim, float(label), float(weight))


def read(path: Path) -> list[Example]:
    with path.open(encoding="utf-8") as f:
        return [parse(json.loads(line), i) for i, line in enumerate(f, 1) if line.strip()]


def shortfall(examples: Sequence[Example], min_labels: int = MIN_LABELS, min_per_class: int = MIN_PER_CLASS) -> str:
    positive = sum(e.label > 0.5 for e in examples)
    negative = sum(e.label < 0.5 for e in examples)
    if len(examples) >= min_labels and positive >= min_per_class and negative >= min_per_class:
        return ""
    return (
        f"{len(examples)} trusted labels ({positive} supported, {negative} not); "
        f"training needs at least {min_labels}, {min_per_class} per class"
    )

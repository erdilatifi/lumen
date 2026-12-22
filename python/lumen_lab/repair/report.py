from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

import numpy as np

from lumen_lab.repair import units
from lumen_lab.repair.stats import Item, Row, estimate, interval, resample

CUT = 0.5
FULL_BUDGET_MS = 60_000
BUDGETS = (FULL_BUDGET_MS, 8_000)
SETS = ("K", "N", "O")
Labels = dict[str, tuple[bool, bool]]


@dataclass(frozen=True)
class Meta:
    collection: str
    group: str
    kind: str

    @property
    def should_abstain(self) -> bool:
        return self.group == "O" or self.kind == "unanswerable"


@dataclass(frozen=True)
class Study:
    arms: dict[str, list[dict[str, Any]]]
    meta: dict[str, Meta]
    scores: dict[str, float]
    labels: Labels
    extras: frozenset[str]

    def judged(self, unit: str) -> bool:
        return self.scores[unit] > CUT

    def item(self, unit: str, budget_ms: int) -> Item:
        counts = budget_ms < FULL_BUDGET_MS or unit not in self.extras
        label = self.labels.get(unit) if counts else None
        return Item(self.judged(unit), label[0] if label else None)

    def rows(self, arm: str, budget_ms: int, keep: Callable[[Meta], bool] = lambda _: True) -> list[Row]:
        limit = None if budget_ms >= FULL_BUDGET_MS else float(budget_ms)
        drop = {r["question"]: r for r in self.arms[units.DROP]}
        out = []
        for record in sorted(self.arms[arm], key=lambda r: str(r["question"])):
            question = record["question"]
            meta = self.meta[question]
            if not keep(meta):
                continue
            base = drop[question]
            kept = tuple(
                self.item(units.uid(question, units.DROP, s["sentence"]), budget_ms) for s in units.released(base)
            )
            back = units.repaired(record, limit) if arm != units.DROP else []
            repaired = tuple(self.item(units.uid(question, arm, s["sentence"]), budget_ms) for s in back)
            out.append(Row(meta.collection, base["draft_sentences"], kept, repaired))
        return out

    def usefulness(self, budget_ms: int, keep: Callable[[Meta], bool] = lambda _: True) -> tuple[float | None, int]:
        limit = None if budget_ms >= FULL_BUDGET_MS else float(budget_ms)
        answers = [
            self.labels[unit][1]
            for record in self.arms["quote"]
            if keep(self.meta[record["question"]])
            for s in units.repaired(record, limit)
            if (unit := units.uid(record["question"], "quote", s["sentence"])) in self.labels
            and self.item(unit, budget_ms).label is not None
        ]
        return (sum(answers) / len(answers) if answers else None), len(answers)

    def abstained(self, arm: str) -> set[str]:
        return {r["question"] for r in self.arms[arm] if r["abstained"] is not None}


def loose(study: Study, keep: Callable[[Meta], bool] = lambda _: True) -> dict[str, Any] | None:
    rows = []
    for record in sorted(study.arms[units.DROP], key=lambda r: str(r["question"])):
        meta = study.meta[record["question"]]
        if not keep(meta):
            continue
        sentences = tuple(
            (s["released"], study.judged(units.uid(record["question"], units.DROP, s["sentence"])))
            for s in record["sentences"]
        )
        kept = tuple(Item(j) for released, j in sentences if released)
        added = tuple(Item(j) for released, j in sentences if not released)
        rows.append(Row(meta.collection, record["draft_sentences"], kept, added))
    if not rows:
        return None
    out = estimate(rows, judge_only=True)
    return {k: out[k] for k in ("gain", "unsupported_released", "counts", "source")}


def against_loose(study: Study, arm: str, budget_ms: int) -> dict[str, Any]:
    drop = {r["question"]: r for r in study.arms[units.DROP]}
    records = sorted(study.arms[arm], key=lambda r: str(r["question"]))
    totals = np.zeros((len(records), 5))
    for at, (record, row) in enumerate(zip(records, study.rows(arm, budget_ms), strict=True)):
        question = record["question"]
        every = [units.uid(question, units.DROP, s["sentence"]) for s in drop[question]["sentences"]]
        shown = row.kept + row.repaired
        totals[at] = (
            row.drafted,
            len(shown),
            sum(i.judged for i in shown),
            len(every),
            sum(study.judged(u) for u in every),
        )
    sampled = resample(totals, [study.meta[r["question"]].collection for r in records])
    values = np.vstack([totals.sum(axis=0), sampled])
    drafted, shown_count, shown_right, all_count, all_right = values.T
    with np.errstate(divide="ignore", invalid="ignore"):
        wrong = np.where(shown_count > 0, 1 - shown_right / shown_count, 1.0)
        wrong_loose = np.where(all_count > 0, 1 - all_right / all_count, 1.0)
        supported = np.where(drafted > 0, (shown_right - all_right) / drafted, 0.0)
    unsupported = wrong - wrong_loose
    return {
        "unsupported_minus_loose": interval(float(unsupported[0]), unsupported[1:]),
        "supported_share_of_draft_minus_loose": interval(float(supported[0]), supported[1:]),
    }

import math
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np

from lumen_lab.stats import Estimate, cluster_bootstrap

SWAPS = ("number-near", "number-scale", "unit", "date", "version", "name-near")
CONTROLS = ("exact", "format-number", "format-date", "format-version", "trim")
CAUGHT = frozenset({"unsupported", "contradicted"})
TARGET = 0.90
ALPHA = 0.05
RISE_POINT = 0.01
RISE_UPPER = 0.02
RESAMPLES = 2_000
SEED = 7

Verdicts = Mapping[str, str]


def verdict(row: Mapping[str, Any]) -> str:
    return "contradicted" if row.get("status") == "contradicted" else str(row["verdict"])


def verdicts(rows: Sequence[Mapping[str, Any]], verifier: str) -> dict[str, str]:
    return {r["id"]: verdict(r) for r in rows if r["verifier"] == verifier}


def raised(base: Verdicts, signals: Mapping[str, bool]) -> dict[str, str]:
    return {k: "contradicted" if signals.get(k) and v in ("supported", "partial") else v for k, v in base.items()}


def outcome(item: Mapping[str, Any], v: str) -> bool:
    return v in CAUGHT if item["construction"] in SWAPS else v != "supported"


def rate(items: Sequence[Mapping[str, Any]], system: Verdicts) -> float:
    return float(np.mean([outcome(i, system[i["id"]]) for i in items])) if items else float("nan")


def pooled(items: Sequence[Mapping[str, Any]], system: Verdicts, constructions: Sequence[str]) -> float:
    rates = [rate([i for i in items if i["construction"] == c], system) for c in constructions]
    return float("nan") if any(math.isnan(r) for r in rates) else float(np.mean(rates))


def documents(items: Sequence[Mapping[str, Any]]) -> list[list[Mapping[str, Any]]]:
    groups: dict[str, list[Mapping[str, Any]]] = {}
    for i in items:
        groups.setdefault(i["premise"]["document_id"], []).append(i)
    return list(groups.values())


def interval(items: Sequence[Mapping[str, Any]], statistic: Callable[[list[Any]], float]) -> Estimate:
    return cluster_bootstrap(documents(items), statistic, RESAMPLES, SEED)


def catchable(items: Sequence[Mapping[str, Any]]) -> list[Mapping[str, Any]]:
    return [i for i in items if i["construction"] in SWAPS and not i["rival_in_premise"]]


def one_sided_sign(wins: int, losses: int) -> float:
    n = wins + losses
    if n == 0:
        return 1.0
    return float(sum(math.comb(n, k) for k in range(wins, n + 1)) / 2**n)


def sign(items: Sequence[Mapping[str, Any]], system: Verdicts, base: Verdicts) -> tuple[int, int, float]:
    wins = losses = 0
    for group in documents(catchable(items)):
        a = sum(outcome(i, system[i["id"]]) for i in group)
        b = sum(outcome(i, base[i["id"]]) for i in group)
        wins += a > b
        losses += a < b
    return wins, losses, one_sided_sign(wins, losses)


@dataclass(frozen=True)
class Rise:
    point: float
    upper: float

    @property
    def held(self) -> bool:
        return self.point <= RISE_POINT and self.upper <= RISE_UPPER


def rise(items: Sequence[Mapping[str, Any]], system: Verdicts, base: Verdicts) -> Rise:
    controls = [i for i in items if i["construction"] in CONTROLS]

    def diff(sample: list[Any]) -> float:
        return pooled(sample, system, CONTROLS) - pooled(sample, base, CONTROLS)

    estimate = interval(controls, diff)
    return Rise(estimate.mean, estimate.high)


@dataclass(frozen=True)
class Report:
    name: str
    per_construction: dict[str, Estimate]
    in_context: Estimate
    catch: Estimate
    false_reject: Estimate
    wins: int
    losses: int
    p: float
    rise: Rise

    @property
    def met(self) -> bool:
        return self.catch.mean >= TARGET and self.p < ALPHA and self.rise.held


def report(name: str, items: Sequence[Mapping[str, Any]], system: Verdicts, base: Verdicts) -> Report:
    per = {
        c: interval(
            [i for i in items if i["construction"] == c and not (c in SWAPS and i["rival_in_premise"])],
            lambda s: rate(s, system),
        )
        for c in (*SWAPS, *CONTROLS)
    }
    in_context = [i for i in items if i["construction"] in SWAPS and i["rival_in_premise"]]
    swaps = catchable(items)
    controls = [i for i in items if i["construction"] in CONTROLS]
    wins, losses, p = sign(items, system, base)
    return Report(
        name,
        per,
        interval(in_context, lambda s: rate(s, system)),
        interval(swaps, lambda s: pooled(s, system, SWAPS)),
        interval(controls, lambda s: pooled(s, system, CONTROLS)),
        wins,
        losses,
        p,
        rise(items, system, base),
    )


def pct(e: Estimate) -> str:
    if math.isnan(e.mean):
        return "n/a"
    return f"{100 * e.mean:.1f} [{100 * e.low:.1f}, {100 * e.high:.1f}]"


def table(reports: Sequence[Report], items: Sequence[Mapping[str, Any]]) -> str:
    counts = {
        c: sum(i["construction"] == c and not (c in SWAPS and i["rival_in_premise"]) for i in items)
        for c in (*SWAPS, *CONTROLS)
    }
    head = "| Construction | n | " + " | ".join(r.name for r in reports) + " |\n| --- | --- |" + " --- |" * len(reports)
    lines = [head]
    for c in (*SWAPS, *CONTROLS):
        kind = "catch" if c in SWAPS else "false reject"
        lines.append(
            f"| {c} ({kind}) | {counts[c]} | " + " | ".join(pct(r.per_construction[c]) for r in reports) + " |"
        )
    n_context = sum(i["construction"] in SWAPS and i["rival_in_premise"] for i in items)
    lines.append(f"| in-context swaps (catch) | {n_context} | " + " | ".join(pct(r.in_context) for r in reports) + " |")
    lines.append("| **pooled catch** | | " + " | ".join(pct(r.catch) for r in reports) + " |")
    lines.append("| **pooled false reject** | | " + " | ".join(pct(r.false_reject) for r in reports) + " |")
    return "\n".join(lines)


def verdict_table(reports: Sequence[Report], baseline: str) -> str:
    lines = [
        f"| System | Sign test vs {baseline}: wins / losses / one-sided p "
        "| False-reject rise: point / upper | No-rise | T1 |",
        "| --- | --- | --- | --- | --- |",
    ]
    for r in reports:
        lines.append(
            f"| {r.name} | {r.wins} / {r.losses} / {r.p:.4f} | {100 * r.rise.point:+.1f} / {100 * r.rise.upper:+.1f} "
            f"| {'held' if r.rise.held else 'broken'} | {'met' if r.met else 'missed'} |"
        )
    return "\n".join(lines)

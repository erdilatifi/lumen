import re
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

NUMBER_ASKED = re.compile(
    r"\b(how (many|much|long|big|large|old|often|fast)|(what|which) (version|number|size|port|year|limit|value))\b",
    re.IGNORECASE,
)
DIGIT = re.compile(r"\d")

Row = Mapping[str, Any]


@dataclass(frozen=True)
class Tradeoff:
    answered: int
    flagged: int
    correct_lost: int
    wrong_caught: int
    unanswerable_caught: int


def crude(row: Row) -> bool:
    return bool(NUMBER_ASKED.search(row.get("question", ""))) and not DIGIT.search(row.get("shown", ""))


def typed(row: Row) -> bool:
    return bool(row.get("missing_slots"))


CHECKS: dict[str, Callable[[Row], bool]] = {"crude number check (M8)": crude, "typed slots": typed}


def tradeoff(rows: Sequence[Row], checks: Mapping[str, Callable[[Row], bool]] = CHECKS) -> dict[str, Tradeoff]:
    answered = [r for r in rows if r["reason"] == "answered"]
    out = {}
    for name, flags in checks.items():
        hit = [r for r in answered if flags(r)]
        out[name] = Tradeoff(
            answered=len(answered),
            flagged=len(hit),
            correct_lost=sum(bool(r["answerable"] and r.get("correct")) for r in hit),
            wrong_caught=sum(bool(r["answerable"] and not r.get("correct")) for r in hit),
            unanswerable_caught=sum(not r["answerable"] for r in hit),
        )
    return out


def table(results: Mapping[str, Tradeoff]) -> str:
    head = ("Check", "Flagged", "Correct lost", "Wrong caught", "Unanswerable caught")
    lines = ["| " + " | ".join(head) + " |", "|" + " --- |" * len(head)]
    for name, t in results.items():
        lines.append(
            f"| {name} | {t.flagged}/{t.answered} | {t.correct_lost} | {t.wrong_caught} | {t.unanswerable_caught} |"
        )
    return "\n".join(lines)

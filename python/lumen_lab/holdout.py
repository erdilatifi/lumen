from typing import Any

from lumen_lab.calibrate import half

DEV = "dev"
HELD_OUT = "heldout"


def split(case: dict[str, Any]) -> str:
    if not case.get("gold_spans"):
        return HELD_OUT if half(case["id"]) else DEV
    return HELD_OUT if case["split"] == "test" else DEV


def counts(cases: list[dict[str, Any]]) -> dict[str, dict[str, int]]:
    out: dict[str, dict[str, int]] = {DEV: {}, HELD_OUT: {}}
    for case in cases:
        kind = "answerable" if case.get("gold_spans") else "unanswerable"
        bucket = out[split(case)]
        bucket[kind] = bucket.get(kind, 0) + 1
    return out

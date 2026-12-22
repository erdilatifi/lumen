from __future__ import annotations

import json
import sys
from collections.abc import Sequence
from pathlib import Path

from lumen_lab.paths import ROOT

FILE = ROOT / "benchmarks" / "tiers" / "preconditions.json"
FORMAT = "lumen-tier-preconditions/1"
EVERY_RUN = ("P1", "P2", "P3")
GPU_RUN = (*EVERY_RUN, "P4")


def needed(kind: str, tier: str, accel: str = "none") -> tuple[str, ...]:
    if accel != "none":
        return GPU_RUN
    if kind == "arms" and tier == "lite":
        return ()
    return EVERY_RUN


def met(path: Path = FILE) -> set[str]:
    body = json.loads(path.read_text(encoding="utf-8"))
    if body.get("format") != FORMAT or set(body.get("met", {})) != set(GPU_RUN):
        raise SystemExit(f"{path}: not a {FORMAT} file")
    found = set()
    for name, record in body["met"].items():
        if record is None:
            continue
        if not isinstance(record, dict) or not all(str(record.get(k) or "").strip() for k in ("date", "evidence")):
            raise SystemExit(f"{path}: {name} needs a date and its evidence, or null")
        found.add(name)
    return found


def missing(kind: str, tier: str, accel: str = "none", path: Path | None = None) -> list[str]:
    held = met(path or FILE)
    return [name for name in needed(kind, tier, accel) if name not in held]


def require(kind: str, tier: str, accel: str = "none") -> None:
    lacking = missing(kind, tier, accel)
    if lacking:
        raise SystemExit(
            f"{kind} at {tier} waits for {', '.join(lacking)} of docs/prereg/2026-12-17-hardware-tiers.md: "
            "benchmarks/tiers/preconditions.json records no evidence for them"
        )


def plan(tiers: Sequence[str]) -> dict[str, bool]:
    for tier in tiers:
        require("arms", tier)
    return {
        "gates": not any(missing("gates", tier) for tier in tiers),
        "probe": not missing("probe", "lite"),
    }


if __name__ == "__main__":
    for job, ready in plan(json.loads(sys.argv[1])).items():
        print(f"{job}={str(ready).lower()}")

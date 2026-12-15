import argparse
import importlib.util
import json
from pathlib import Path

import pytest

from lumen_lab.paths import ROOT

spec = importlib.util.spec_from_file_location("speed", ROOT / "benchmarks" / "verify-speed" / "speed.py")
assert spec is not None and spec.loader is not None
speed = importlib.util.module_from_spec(spec)
spec.loader.exec_module(speed)


def verdicts(tmp_path: Path, wrong: dict[str, int], drop: int = 0) -> argparse.Namespace:
    rows = []
    for name in speed.FLOORS:
        for i, row in enumerate(speed.read(ROOT / speed.CLAIM_SETS[name])):
            right = row["label"] == "supported"
            supported = right != (i < wrong.get(name, 0))
            rows.append({"set": name, "id": row["id"], "verdict": "supported" if supported else "unsupported"})
    path = tmp_path / "verdicts.jsonl"
    path.write_text("".join(json.dumps(r) + "\n" for r in rows[drop:]), encoding="utf-8")
    return argparse.Namespace(verdicts=str(path))


def test_verdicts_at_the_floors_pass(tmp_path: Path) -> None:
    speed.floors(verdicts(tmp_path, {"swaps": 5, "human-adjudicated": 6}))


@pytest.mark.parametrize(("name", "wrong"), [("swaps", 6), ("human-adjudicated", 7)])
def test_one_below_a_floor_fails(tmp_path: Path, name: str, wrong: int) -> None:
    with pytest.raises(SystemExit, match=name):
        speed.floors(verdicts(tmp_path, {name: wrong}))


def test_a_missing_claim_is_refused(tmp_path: Path) -> None:
    with pytest.raises(SystemExit, match="one per whole claim"):
        speed.floors(verdicts(tmp_path, {}, drop=1))

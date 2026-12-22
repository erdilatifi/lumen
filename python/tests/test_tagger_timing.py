import json
import sys
from pathlib import Path
from typing import Any

import pytest

from lumen_lab.pii import tagger_timing as timing
from lumen_lab.pii.worker import fingerprint


def row(p95: float, valid: bool = True) -> dict[str, Any]:
    return {"valid": valid, "p95_ms_per_1000_chars": p95}


def test_the_median_of_three_valid_passes_decides() -> None:
    assert timing.decide([row(390.0), row(450.0), row(400.0)])["passes"] is True
    missed = timing.decide([row(100.0, valid=False), row(400.1), row(390.0), row(500.0)])
    assert missed["passes"] is False
    assert missed["median_p95"] == 400.1


def test_fewer_than_three_valid_passes_decide_nothing() -> None:
    assert timing.decide([row(300.0), row(300.0), row(300.0, valid=False)])["passes"] is None


def test_background_leaves_out_the_own_process() -> None:
    before = timing.Clock(idle=0, total=0, own=0.0)
    assert timing.background(before, timing.Clock(idle=60, total=100, own=35.0)) == pytest.approx(0.05)
    assert timing.background(before, timing.Clock(idle=60, total=100, own=45.0)) == 0.0


def test_every_load_condition_is_named() -> None:
    assert timing.obstacles(0.10, 1000, True, []) == []
    assert len(timing.obstacles(0.11, 999, False, ["rustc.exe"])) == 4


def test_other_documents_are_refused(tmp_path: Path) -> None:
    docs = tmp_path / "docs.jsonl"
    docs.write_text(json.dumps({"id": "a", "text": "one"}) + "\n", encoding="utf-8")
    assert timing.read_docs(docs, {"a": {"text": fingerprint("one")}})[0]["id"] == "a"
    with pytest.raises(ValueError, match="counted run"):
        timing.read_docs(docs, {"a": {"text": fingerprint("two")}})


def test_a_second_timing_is_refused(tmp_path: Path) -> None:
    (tmp_path / "pass-1.json").write_text("{}", encoding="utf-8")
    with pytest.raises(SystemExit, match="timed already"):
        timing.run_all(tmp_path, tmp_path, tmp_path, tmp_path)


@pytest.mark.skipif(sys.platform != "win32", reason="reads the Windows counters")
def test_the_windows_counters_read() -> None:
    assert timing.clock().total > 0
    assert timing.free_mb() > 0
    assert timing.on_mains() in (True, False)
    assert timing.processor()
    assert isinstance(timing.builders(), list)

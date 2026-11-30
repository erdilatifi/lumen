import json
import os
import sys
from collections import Counter
from pathlib import Path

import pytest

from lumen_lab import citeaudit, evidence
from lumen_lab.cli import main
from lumen_lab.paths import ROOT

FIXTURE = Path(__file__).parent / "fixtures" / "revisions-mini"


def binary() -> Path | None:
    named = os.environ.get("LUMEN_BIN")
    candidates = [Path(named)] if named else []
    for name in ("lumen", "lumen.exe"):
        candidates.append(ROOT / "target" / "debug" / name)
    return next((c for c in candidates if c.is_file()), None)


LUMEN = binary()
needs_lumen = pytest.mark.skipif(LUMEN is None, reason="no debug lumen binary; run `cargo build -p lumen-cli` first")


def fixture() -> tuple[list[citeaudit.Citation], dict[str, citeaudit.Expected], dict[str, dict[str, str]]]:
    spans = [json.loads(line) for line in (FIXTURE / "spans.jsonl").read_text(encoding="utf-8").splitlines()]
    pairs = {p["id"]: p for p in map(json.loads, (FIXTURE / "pairs.jsonl").read_text(encoding="utf-8").splitlines())}
    citations, _, expected = citeaudit.validation_set(spans, pairs)
    return citations, expected, pairs


def test_fixture_covers_every_scored_stratum() -> None:
    _, expected, _ = fixture()
    counts = Counter(citeaudit.group(expected).values())
    assert counts == {"T0": 3, "T1 intact": 2, "T1 moved": 3, "T4": 2, "T2": 1, "T3": 1}


def test_records_quote_the_old_revision_at_their_positions(tmp_path: Path) -> None:
    citations, _, pairs = fixture()
    path = tmp_path / "evidence.jsonl"
    evidence.write_records(citations, path)
    assert b"\r" not in path.read_bytes()
    records = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
    assert len(records) == len(citations) == 12
    for record in records:
        assert record["format"] == "lumen-evidence/0.1"
        quote, position = record["claims"][0]["evidence"][0]["selector"]
        source = record["sources"][0]
        old = pairs[f"mini/r1..r2:{source['source'].split('/', 1)[1]}"]["old"]
        assert old[position["start"] : position["end"]] == quote["exact"] == source["text"]
        assert source["offset"] == position["start"]


@needs_lumen
def test_rust_recheck_agrees_with_constructed_verdicts_and_the_python_audit(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    argv = ["lumen-lab", "evidence-recheck", "--validate", str(FIXTURE), "--lumen", str(LUMEN)]
    monkeypatch.setattr(sys, "argv", [*argv, "--name", "fixture", "--out-dir", str(tmp_path)])
    with pytest.raises(SystemExit) as stop:
        main()
    assert stop.value.code == 0
    report = json.loads((tmp_path / "fixture.json").read_text(encoding="utf-8"))
    assert report["parity"] == {"items": 12, "equal": 12, "differ": []}
    assert report["agreement"] == {"T0": [3, 3], "T1 intact": [2, 2], "T1 moved": [3, 3], "T4": [2, 2], "all": [10, 10]}


@needs_lumen
def test_recheck_reports_a_missing_binary_as_an_input_error(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    argv = ["lumen-lab", "evidence-recheck", "--validate", str(FIXTURE), "--lumen", str(tmp_path / "absent")]
    monkeypatch.setattr(sys, "argv", [*argv, "--out-dir", str(tmp_path)])
    with pytest.raises(SystemExit) as stop:
        main()
    assert stop.value.code == 2

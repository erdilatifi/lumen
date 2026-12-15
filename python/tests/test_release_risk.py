import json
import shutil
from pathlib import Path

import pytest

from lumen_lab import release_risk
from lumen_lab.paths import ROOT


def test_the_shipped_default_is_under_the_release_risk_cap() -> None:
    assert release_risk.problems() == []


@pytest.fixture
def copy(tmp_path: Path) -> Path:
    record = json.loads((ROOT / release_risk.RECORD).read_text(encoding="utf-8"))
    names = [release_risk.RECORD, release_risk.LEDGER, release_risk.PIPELINE, record["result"]]
    for name in [*names, *release_risk.DECIDING]:
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / name, tmp_path / name)
    return tmp_path


def edit(root: Path, name: str, old: str, new: str) -> None:
    text = (root / name).read_text(encoding="utf-8")
    assert old in text
    (root / name).write_text(text.replace(old, new, 1), encoding="utf-8")


def test_a_margin_change_needs_a_new_figure(copy: Path) -> None:
    margin = "crates/lumen-verify/src/margin.rs"
    edit(copy, margin, "pub const NLI: f32 = 0.", "pub const NLI: f32 = 0.0")
    found = release_risk.problems(copy)
    assert any("shipped margin" in p for p in found)
    assert any("changed since" in p for p in found)


def test_a_premise_selection_change_needs_a_new_figure(copy: Path) -> None:
    edit(copy, "crates/lumen-verify/src/claims.rs", "const PREMISES: usize = 3;", "const PREMISES: usize = 4;")
    assert any("changed since" in p for p in release_risk.problems(copy))


def test_a_figure_above_the_cap_fails(copy: Path) -> None:
    record = json.loads((copy / release_risk.RECORD).read_text(encoding="utf-8"))
    result = json.loads((copy / record["result"]).read_text(encoding="utf-8"))
    point = result["runs"]["product"]["verdict_point"]
    point["errors"] = point["released"] // 10
    point["risk"] = point["errors"] / point["released"]
    (copy / record["result"]).write_text(json.dumps(result), encoding="utf-8")
    assert any("above the cap" in p for p in release_risk.problems(copy))


def test_a_change_to_tests_alone_keeps_the_figure(copy: Path) -> None:
    claims = copy / "crates/lumen-verify/src/claims.rs"
    before = release_risk.fingerprint(copy)
    claims.write_text(claims.read_text(encoding="utf-8") + "\nfn added_below_the_tests() {}\n", encoding="utf-8")
    assert release_risk.fingerprint(copy) == before

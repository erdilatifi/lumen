import json
from pathlib import Path
from typing import Any

import pytest

from lumen_lab.learnsim.data import Claim
from lumen_lab.recipe import gate

Row = tuple[int, int, float]
HELPS: list[Row] = [
    (1, 1, 0.9),
    (1, 1, 0.8),
    (1, 1, 0.95),
    (1, 1, 0.85),
    (0, 1, 0.6),
    (0, 1, 0.7),
    (0, 0, 0.99),
    (0, 0, 0.99),
]
FLAT: list[Row] = [(1, 1, 0.9), (1, 1, 0.9), (0, 0, 0.6), (0, 0, 0.6)]


def items(name: str, rows: list[Row], hypothesis: str = "h2", seeds: tuple[int, ...] = gate.SEEDS) -> list[Any]:
    return [
        {
            "hypothesis": hypothesis,
            "seed": seed,
            "collection": name,
            "index": 100 + 3 * i,
            "label": label,
            "windows": 1,
            "scores": {"recorded": 0.51, "base": 0.52, "head": score},
            "preds": {"none": pred, "l1-recorded": 0, "l1-base": 0, "l3": 0, "l1+l3": 0},
        }
        for seed in seeds
        for i, (label, pred, score) in enumerate(rows)
    ]


def save(path: Path, rows: list[Any]) -> Path:
    path.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
    return path


def claims(rows: list[Row]) -> list[Claim]:
    return [Claim("x", i, label, pred, score, 0) for i, (label, pred, score) in enumerate(rows)]


def test_each_fold_is_read_at_the_cut_the_other_fold_chose() -> None:
    first, second = gate.crossfit(claims(HELPS))
    assert first == {"cut": 0.8, "gain": 25.0}
    assert second == {"cut": 0.7, "gain": 0.0}


def test_a_cell_is_the_mean_of_its_folds_and_the_file_order_does_not_matter(tmp_path: Path) -> None:
    rows = items("a", HELPS) + items("b", FLAT)
    found = gate.gate(save(tmp_path / "items.jsonl", rows), subsets=2)
    a, b = found["subsets"]
    assert a["fold_gains"] == [[25.0, 0.0]] * 5
    assert a["gain"] == 12.5 and a["hindsight_gain"] == 25.0
    assert b["gain"] == b["hindsight_gain"] == 0.0
    assert found["hindsight_beats_margin"] == found["subsets_above_margin"] == 1 and not found["passes"]
    assert gate.gate(save(tmp_path / "reversed.jsonl", rows[::-1]), subsets=2) == found


def test_h5_items_are_ignored(tmp_path: Path) -> None:
    rows = items("a", FLAT)
    alone = gate.gate(save(tmp_path / "h2.jsonl", rows), subsets=1)
    both = gate.gate(save(tmp_path / "both.jsonl", items("a", HELPS, "h5") + rows), subsets=1)
    assert alone == both


def test_a_fold_with_one_class_gains_nothing() -> None:
    rows: list[Row] = [(1, 1, 0.9), (1, 1, 0.9), (1, 1, 0.6), (0, 1, 0.6), (1, 1, 0.7), (0, 1, 0.7)]
    first, second = gate.crossfit(claims(rows))
    assert first == {"cut": 0.9, "gain": 0.0}
    assert second["gain"] == 0.0


def test_the_rule_needs_three_subsets_above_the_margin() -> None:
    for above, passes in ((2, False), (3, True), (4, True)):
        assert gate.rule([1.01] * above + [1.0] * (11 - above)) == {"subsets_above_margin": above, "passes": passes}


def test_a_missing_cell_or_a_repeated_claim_is_refused(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="expected 1 subsets"):
        gate.gate(save(tmp_path / "short.jsonl", items("a", FLAT, seeds=(0, 1, 2, 3))), subsets=1)
    with pytest.raises(ValueError, match="expected 11 subsets"):
        gate.gate(save(tmp_path / "one.jsonl", items("a", FLAT)))
    with pytest.raises(ValueError, match="appears twice"):
        gate.gate(save(tmp_path / "twice.jsonl", items("a", FLAT) * 2), subsets=1)


def test_only_the_item_file_is_read(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    path = save(tmp_path / "items.jsonl", items("a", FLAT))
    opened: list[Path] = []
    original = Path.open

    def spy(self: Path, *args: Any, **kwargs: Any) -> Any:
        opened.append(self)
        return original(self, *args, **kwargs)

    monkeypatch.setattr(Path, "open", spy)
    gate.gate(path, subsets=1)
    assert opened == [path]

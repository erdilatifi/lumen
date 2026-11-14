from pathlib import Path

import pytest

from lumen_lab.gate import compare, load, save


def recall(values: list[float]) -> dict[str, float]:
    return {f"q{i}": v for i, v in enumerate(values)}


def test_identical_runs_pass() -> None:
    base = recall([1.0, 0.0, 0.5] * 50)
    verdict = compare(base, base)
    assert verdict.passed
    assert verdict.comparison.delta.mean == 0


def test_large_drop_fails_on_size() -> None:
    base = recall([1.0] * 150)
    worse = recall([1.0] * 140 + [0.0] * 10)
    verdict = compare(worse, base)
    assert not verdict.passed
    assert any("dropped" in r for r in verdict.reasons)


def test_small_consistent_drop_fails_on_significance() -> None:
    base = recall([1.0] * 150)
    worse = recall([1.0] * 146 + [0.0] * 4)
    verdict = compare(worse, base)
    assert verdict.comparison.delta.mean > -0.03
    assert any("significantly" in r for r in verdict.reasons)


def test_noise_in_both_directions_passes() -> None:
    base = recall([1.0, 0.0] * 75)
    mixed = recall([0.0, 1.0] * 2 + [1.0, 0.0] * 73)
    assert compare(mixed, base).passed


def test_missing_questions_are_reported() -> None:
    base = recall([1.0] * 100)
    partial = {k: v for k, v in list(base.items())[:80]}
    verdict = compare(partial, base)
    assert verdict.missing == 20
    assert not verdict.passed


def test_no_overlap_is_an_error() -> None:
    with pytest.raises(ValueError):
        compare({"a": 1.0}, {"b": 1.0})


def test_baseline_round_trip(tmp_path: Path) -> None:
    path = tmp_path / "baseline.json"
    save(path, {"b": 0.5, "a": 1.0}, {"eval_set": "smoke"})
    assert load(path) == {"a": 1.0, "b": 0.5}

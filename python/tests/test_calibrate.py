import argparse
import json
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from lumen_lab import cli
from lumen_lab.calibrate import (
    Example,
    answer_examples,
    calibrate,
    crc_threshold,
    examples,
    fit_logistic,
    fixed_sequence_threshold,
    payload,
    risk_curve,
    selective_curve,
    selective_grid,
    selective_point,
)

ROOT = Path(__file__).parents[2]
FIXTURE = json.loads((ROOT / "python" / "tests" / "fixtures" / "selective_risk.json").read_text())


def fixture_arrays() -> tuple[np.ndarray, np.ndarray]:
    groups = FIXTURE["groups"]
    scores = np.concatenate([np.full(g["count"], g["score"]) for g in groups])
    wrong = np.concatenate([np.arange(g["count"]) < g["wrong"] for g in groups])
    return scores, wrong


def shares(total: int, answered: int, wrong: int) -> tuple[np.ndarray, np.ndarray]:
    return np.where(np.arange(total) < answered, 0.9, 0.1), np.arange(total) < wrong


def mixed_rows(seed: int, accuracy: float, n: int = 2000) -> list[Example]:
    rng = np.random.default_rng(seed)
    return [
        Example(float(t), 0.05, bool(rng.uniform() < (accuracy if t > 0.55 else 0.2)), f"c{i}")
        for i, t in enumerate(rng.uniform(0.2, 0.95, n))
    ]


def test_logistic_recovers_direction() -> None:
    rng = np.random.default_rng(1)
    x = rng.uniform(0, 1, size=(400, 1))
    y = (rng.uniform(0, 1, 400) < 1 / (1 + np.exp(-(8 * x[:, 0] - 4)))).astype(float)
    w = fit_logistic(x, y, offset=0.0)
    assert 5 < w[1] < 11
    assert -6 < w[0] < -2


def test_risk_curve_upper_bound_is_conservative() -> None:
    scores = np.array([0.9, 0.8, 0.7, 0.2])
    wrong = np.array([False, False, True, True])
    curve = risk_curve(scores, wrong)
    at = {round(p.threshold, 2): p for p in curve}
    assert at[0.8].risk == 0
    assert at[0.8].coverage == 0.5
    assert at[0.8].risk_upper == 1 / 5
    assert at[0.2].risk == 0.5
    assert at[1.0].coverage == 0


def test_crc_picks_lowest_threshold_meeting_target() -> None:
    scores = np.linspace(0, 1, 101)
    wrong = scores < 0.3
    chosen = crc_threshold(risk_curve(scores, wrong), target=0.05)
    assert chosen.risk_upper <= 0.05
    assert 0.25 <= chosen.threshold <= 0.31


def test_unanswerable_and_missed_cases_are_negatives() -> None:
    rows = [
        {"case_id": "a", "signals": {"top_score": 0.9, "gap": 0.1}, "recall_at_budget": 1.0},
        {"case_id": "b", "signals": {"top_score": 0.4, "gap": 0.0}, "recall_at_budget": 0.2},
        {"case_id": "c", "signals": {"top_score": 0.3, "gap": 0.0}},
    ]
    assert [e.good for e in examples(rows)] == [True, False, False]


def test_calibration_separates_strong_from_weak_retrieval() -> None:
    rng = np.random.default_rng(3)
    rows = [Example(float(t), 0.05, bool(t > 0.55), f"c{i}") for i, t in enumerate(rng.uniform(0.2, 0.95, 600))]
    result = calibrate(rows, target=0.05)
    assert result.model.w_top > 0
    assert result.chosen.risk_upper <= 0.05
    assert result.chosen.coverage > 0.4


def test_answer_labels_come_from_the_judge_and_forced_abstentions_are_never_answered() -> None:
    signals = {"top_score": 0.8, "gap": 0.1}
    rows = [
        {"case_id": "a", "signals": signals, "coverage": 1.0, "judge": {"verdict": "correct"}},
        {"case_id": "b", "signals": signals, "coverage": None, "judge": {"verdict": "partial"}},
        {"case_id": "u", "signals": signals, "coverage": 0.5},
        {"case_id": "r", "signals": signals, "coverage": None, "abstain_reason": "no_evidence"},
        {"case_id": "p", "signals": signals, "coverage": 1.0},
        {"case_id": "e", "signals": signals, "coverage": 1.0, "error": "provider not used: extractive"},
    ]
    got = {e.case_id: e for e in answer_examples(rows, answerable={"a", "b", "r", "p", "e"})}
    assert sorted(got) == ["a", "b", "r", "u"]
    assert [got[k].good for k in "abru"] == [True, False, False, False]
    assert got["b"].coverage == 0.0
    assert not got["r"].gated


def test_answer_calibration_learns_coverage_and_never_answers_forced_abstentions() -> None:
    rng = np.random.default_rng(5)
    rows = []
    for i, cov in enumerate(rng.uniform(0, 1, 600)):
        rows.append(Example(0.7, 0.05, bool(rng.uniform() < cov**2), f"g{i}", float(cov)))
    rows += [Example(0.9, 0.2, False, f"f{i}", 1.0, gated=False) for i in range(100)]
    result = calibrate(rows, target=0.1, answers=True)
    assert result.model.w_coverage > 1
    assert result.chosen.risk_upper <= 0.1
    assert 0 < result.chosen.coverage < 600 / 700


def test_payload_stores_the_chosen_point() -> None:
    rng = np.random.default_rng(5)
    rows = [Example(float(t), 0.05, bool(t > 0.55), f"c{i}") for i, t in enumerate(rng.uniform(0.2, 0.95, 400))]
    result = calibrate(rows, target=0.05)
    body = payload(result, 0.05, 0.1, "test")
    assert body["chosen"] == result.chosen.__dict__
    assert body["chosen"]["threshold"] == body["threshold"]
    assert set(body["chosen"]) == {"threshold", "coverage", "risk", "risk_upper"}


def test_marginal_and_selective_risk_match_the_rust_fixture() -> None:
    scores, wrong = fixture_arrays()
    marginal = {p.threshold: p for p in risk_curve(scores, wrong)}
    selective = {p.threshold: p for p in selective_curve(scores, wrong)}
    for row in FIXTURE["risks"]:
        t = row["threshold"]
        assert marginal[t].risk == row["marginal"][0] / row["marginal"][1]
        assert selective[t].risk == row["selective"][0] / row["selective"][1]
    for row in FIXTURE["chosen"]:
        found = fixed_sequence_threshold(scores, wrong, FIXTURE["grid"], row["target"], FIXTURE["delta"])
        assert found == row["threshold"]
    assert crc_threshold(risk_curve(scores, wrong), 0.05).threshold == 0.7


def test_the_stored_curve_counts_wrong_answers_over_all_questions() -> None:
    stored = json.loads((ROOT / "benchmarks" / "results" / "rust-synth-a3-context-calibration.json").read_text())
    n = stored["calibration_cases"]
    near = sorted(stored["curve"], key=lambda p: abs(p["threshold"] - stored["threshold"]))[:2]
    counts = sorted((round(p["coverage"] * n), round(p["risk"] * n)) for p in near)
    assert (n, counts) == (140, [(38, 5), (40, 7)])
    scores, wrong = shares(n, 39, 6)
    assert f"{39 / n:.1%}" == "27.9%"
    assert {p.threshold: p for p in risk_curve(scores, wrong)}[0.9].risk == 6 / 140
    assert selective_point(scores, wrong, 0.9).risk == 6 / 39


def test_selective_calibration_is_stricter_and_says_what_it_is() -> None:
    rows = mixed_rows(7, 0.98)
    marginal = calibrate(rows, target=0.05)
    selective = calibrate(rows, target=0.05, risk_kind="selective")
    assert selective.found and marginal.found
    assert selective.chosen.risk_upper <= 0.05
    assert 0 < selective.chosen.coverage <= marginal.chosen.coverage
    assert payload(selective, 0.05, 0.1, "test")["risk_kind"] == "selective"
    assert payload(marginal, 0.05, 0.1, "test")["risk_kind"] == "marginal"


def test_selective_calibration_reports_no_coverage_when_nothing_passes() -> None:
    result = calibrate(mixed_rows(9, 0.6), target=0.05, risk_kind="selective")
    assert not result.found
    assert (result.chosen.threshold, result.chosen.coverage, result.chosen.risk_upper) == (1.0, 0.0, 1.0)


def test_selective_grid_comes_from_the_fit_half_and_needs_a_positive_target() -> None:
    fit_scores = np.concatenate([np.linspace(0, 1, 500), np.full(100, -np.inf)])
    grid = selective_grid(fit_scores, held=600, target=0.05)
    assert grid == sorted(grid, reverse=True)
    assert int((fit_scores >= grid[0]).sum()) == 2 * 59
    assert grid[-1] == 0.0
    with pytest.raises(ValueError, match="target in"):
        selective_grid(fit_scores, held=600, target=0.0)


class Recorder:
    def __init__(self) -> None:
        self.sent: list[dict[str, Any]] = []

    def get(self, path: str) -> dict[str, float]:
        return {"retrieval_floor": 0.35}

    def put(self, path: str, body: dict[str, Any]) -> None:
        self.sent.append(body)


def test_publishing_a_selective_calibration_keeps_the_marginal_file_and_says_nothing_passed(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    (tmp_path / "benchmarks" / "results").mkdir(parents=True)
    monkeypatch.setattr(cli, "ROOT", tmp_path)
    result = calibrate(mixed_rows(9, 0.6), target=0.05, risk_kind="selective")
    args = argparse.Namespace(target_risk=0.05, default=False)
    client = Recorder()
    cli.publish_calibration(client, "docs", result, args, cli.calibration_method("selective"), "run")
    assert [f.name for f in (tmp_path / "benchmarks" / "results").iterdir()] == ["run-selective-calibration.json"]
    assert client.sent[0]["risk_kind"] == "selective"
    assert "conformal" not in client.sent[0]["source"]
    assert "NO THRESHOLD meets 5% selective risk" in capsys.readouterr().out

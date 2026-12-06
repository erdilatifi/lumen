import numpy as np

from lumen_lab.calibrate import (
    Example,
    answer_examples,
    calibrate,
    crc_threshold,
    examples,
    fit_logistic,
    payload,
    risk_curve,
)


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

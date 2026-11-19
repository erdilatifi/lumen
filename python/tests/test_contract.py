from datetime import UTC, datetime, timedelta

from lumen_lab.contract import attach, binom_cdf, choose, due, fit, grid, steps, upper_bound


def rows(answered_right: int, answered_wrong: int, abstained: int, confidence: float = 0.9) -> list[dict[str, object]]:
    right = [{"answered": True, "correct": True, "answerable": True, "confidence": confidence}] * answered_right
    wrong = [{"answered": True, "correct": False, "answerable": False, "confidence": confidence}] * answered_wrong
    held = [{"answered": False, "correct": False, "answerable": True, "confidence": None}] * abstained
    return right + wrong + held


def test_clopper_pearson_upper_bound() -> None:
    assert abs(upper_bound(0, 100, 0.05) - (1 - 0.05 ** (1 / 100))) < 1e-9
    assert abs(binom_cdf(3, 50, upper_bound(3, 50, 0.05)) - 0.05) < 1e-9
    assert upper_bound(0, 0, 0.05) == 1.0
    assert upper_bound(5, 100, 0.05) > 0.05


def test_grid_starts_at_the_deployed_threshold() -> None:
    assert grid(0.9) == [0.9, 0.92, 0.94, 0.96, 0.98]


def test_choose_takes_the_cheapest_certified_threshold() -> None:
    data = rows(300, 3, 20) + [{"answered": True, "correct": False, "answerable": True, "confidence": 0.85}] * 30
    candidates = steps(data, [0.8, 0.9], 0.05, 5.0)
    assert candidates[0].upper > 0.1 >= candidates[1].upper
    chosen = choose(candidates, 0.1)
    assert chosen is not None and chosen.threshold == 0.9
    assert choose(candidates, 0.01) is None


def test_fit_states_the_guarantee_or_its_absence() -> None:
    corpus = {"collection": "c", "documents": {"d": "1:h"}}
    made = fit(rows(300, 3, 20), 0.8, 0.1, 0.05, 5.0, {}, corpus, 30, 0.1)
    assert made["threshold"] == 0.8 and made["guarantee"].startswith("With 95% confidence, at most 10%")
    none = fit(rows(10, 5, 0), 0.8, 0.1, 0.05, 5.0, {}, corpus, 30, 0.1)
    assert none["threshold"] is None and none["guarantee"].startswith("No threshold")


def test_due_lists_each_trigger() -> None:
    corpus = {"collection": "c", "documents": {f"d{i}": "1:h" for i in range(10)}}
    made = fit(rows(300, 3, 20), 0.8, 0.1, 0.05, 5.0, {}, corpus, 30, 0.1)
    now = datetime.now(UTC)
    assert due(made, now, corpus["documents"]) == []
    changed = {**corpus["documents"], "d0": "2:x", "d1": "2:y"}
    later = now + timedelta(days=31)
    reasons = due(made, later, changed, rows(10, 10, 0))
    assert len(reasons) == 3


def test_attach_carries_the_contract_and_moves_the_threshold_only_when_certified() -> None:
    corpus = {"collection": "c", "documents": {"d": "1:h"}}
    calibration_set = {"run": "r", "questions": 323}
    live = {"threshold": 0.7, "bias": -6.0}
    made = fit(rows(300, 3, 20), 0.8, 0.1, 0.05, 5.0, calibration_set, corpus, 30, 0.1)
    attached = attach(live, made)
    assert attached["threshold"] == 0.8 and attached["bias"] == -6.0
    assert attached["contract"]["guarantee"] == made["guarantee"]
    assert attached["contract"]["bound"] == made["observed"]["upper"]
    assert attached["contract"]["calibration_run"] == "r" and attached["contract"]["recalibrate_after_days"] == 30
    none = attach(live, fit(rows(10, 5, 0), 0.8, 0.1, 0.05, 5.0, calibration_set, corpus, 30, 0.1))
    assert none["threshold"] == 0.7 and none["contract"]["threshold"] is None and none["contract"]["bound"] is None

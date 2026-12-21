import itertools
from typing import Any

import numpy as np
import pytest

from lumen_lab.capeval import drift_suite as d


def test_rates_change_at_a_third() -> None:
    for kind in d.CHANGES:
        rates = d.rates(kind, 0.05, 0.4, 100)
        assert np.all(rates[:33] == 0.05)
        assert rates[33] >= 0.05
    assert np.all(d.rates("sudden", 0.05, 0.4, 100)[33:] == 0.4)
    assert np.all(d.rates("none", 0.05, 0.4, 100) == 0.05)
    gradual = d.rates("gradual", 0.05, 0.4, 100)
    assert gradual[33] == 0.05
    assert np.all(np.diff(gradual) >= 0)
    assert gradual[-1] == pytest.approx(0.4)
    assert set(d.rates("recurring", 0.05, 0.4, 100)[33:]) == {0.05, 0.4}


@pytest.mark.parametrize("kind", ["none", *d.CHANGES])
def test_streams_are_reproducible_and_seeds_differ(kind: str) -> None:
    first = d.streams(kind, 0.1, 0.4, 50, 200, d.SCORING_SEED)
    assert first == d.streams(kind, 0.1, 0.4, 50, 200, d.SCORING_SEED)
    assert first != d.streams(kind, 0.1, 0.4, 50, 200, d.TUNING_SEED)
    assert all(len(s) == 50 and set(s) <= {"0", "1"} for s in first)


def test_noisy_streams_keep_the_mean() -> None:
    rows = d.streams("noisy", 0.1, 0.4, 100, 4000, 1)
    after = np.mean([s[33:].count("1") / 67 for s in rows])
    assert after == pytest.approx(0.4, abs=0.02)


def test_censored_delay_counts_early_and_missed_alarms_as_misses() -> None:
    assert d.censored(10, 10, 30) == 1
    assert d.censored(9, 10, 30) == 21
    assert d.censored(-1, 10, 30) == 21


def test_choose_respects_the_false_alarm_budget_before_detection() -> None:
    n = 30
    quiet = [[5] * 10, [-1] * 10]
    changed = [[10] * 10, [20] * 10]
    assert d.choose(quiet, changed, n) == 1
    assert d.choose([[-1] * 10, [-1] * 10], changed, n) == 0
    assert d.choose([[1] * 10, [-1, *[1] * 9]], changed, n) == 1


def test_clopper_pearson_matches_known_values() -> None:
    low, high = d.clopper_pearson(5, 100)
    assert low == pytest.approx(0.016432, abs=1e-5)
    assert high == pytest.approx(0.112835, abs=1e-5)
    assert d.clopper_pearson(0, 10)[0] == 0.0
    assert d.clopper_pearson(10, 10)[1] == 1.0


def test_a_win_needs_the_whole_interval_above_zero() -> None:
    assert d.outcome((0.01, 0.2)) == "win"
    assert d.outcome((0.0, 0.2)) == "tie"
    assert d.outcome((-0.2, 0.0)) == "tie"
    assert d.outcome((-0.2, -0.01)) == "loss"


def monitor(p0: float, batch: list[str]) -> tuple[list[float], list[int]]:
    return [1.0, 2.0, 0.05], [alarm(s, 2) for s in batch]


def alarm(stream: str, need: int) -> int:
    hits = 0
    for index, outcome in enumerate(stream):
        hits += outcome == "1"
        if hits == need:
            return index
    return -1


def detector(batch: list[str], settings: list[dict[str, Any]]) -> list[list[int]]:
    return [[alarm(s, setting["need"]) for s in batch] for setting in settings]


def test_suite_reports_every_cell_and_marks_an_over_budget_arm() -> None:
    found = d.suite(
        monitor,
        {"fake": detector},
        budgets=(50,),
        count=200,
        tuning_count=100,
        settings=lambda name: [{"need": need} for need in (1, 30)],
    )
    cells = found["cells"]
    assert len(cells) == len(d.BASES) * (1 + len(d.CHANGES) * len(d.RAISED))
    quiet = [c for c in cells if c["kind"] == "none"]
    assert all(c["false_alarms"]["lumen"]["interval"][0] > d.FALSE_ALARM for c in quiet)
    assert {c["versus"]["fake"]["detection"]["outcome"] for c in cells if c["kind"] != "none"} == {"over budget"}
    assert [t["over budget"] for t in found["tally"]] == [len(d.BASES) * len(d.CHANGES) * len(d.RAISED)] * 2
    assert all(t["setting"] == {"need": 30} for t in found["tuning"])
    assert [(s["p0"], s["n"]) for s in found["smallest_change"]] == list(itertools.product(d.BASES, (50,)))
    assert found["smallest_change"][0]["claims"] == 2500

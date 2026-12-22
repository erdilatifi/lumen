import json
from dataclasses import asdict
from pathlib import Path
from typing import Any

import pytest

from lumen_lab.capeval import drift_6b as b
from lumen_lab.capeval import drift_suite as d

STAGE_6_SEEDS = {2026122101, 2026122102}
DEV_SEEDS = set(range(77001, 77008)) | set(range(78000, 78033))


def test_scored_seeds_are_new_and_separate() -> None:
    scored = b.SEEDS["scored"]
    values = {scored.tuning, scored.scoring, scored.lifetime}
    assert values == {2026122212, 2026122211, 2026122213}
    assert len(values) == 3
    assert not values & (STAGE_6_SEEDS | DEV_SEEDS)
    dev = b.SEEDS["dev"]
    assert (dev.tuning, dev.scoring, dev.lifetime) == (78000, 78001, 78002)


def test_grids_match_the_preregistration() -> None:
    cusum = b.cusum_grid()
    assert len(cusum) == 132
    assert all(setting in cusum for setting in d.grid("cusum"))
    assert [(s["delta"], s["lambda_"], s["min_num_instances"]) for s in cusum[:3]] == [
        (0.0, 1, 1),
        (0.0, 1, 10),
        (0.0, 2, 1),
    ]
    grid = b.horizon_grid()
    assert len(grid) == 24
    assert {(s["mult"], s["gamma"]) for s in grid} == {
        (m, g) for m in (1.5, 2.0, 3.0, 4.0) for g in (0.0, 1.0, 2.0, 4.0, 6.0, 8.0)
    }
    assert grid[0] == {"mult": 1.5, "gamma": 0.0}
    assert grid[1] == {"mult": 1.5, "gamma": 1.0}


def design(p0: float, mult: float, gamma: float, n: int) -> dict[str, Any]:
    return {
        "p0": p0,
        "alternative": mult * p0,
        "gamma": gamma,
        "horizon": n,
        "h": 1.0,
        "window_bound": 0.04,
        "tail_bound": 0.005,
        "lifetime_bound": 0.045,
    }


def first_pair(stream: str) -> int:
    at = stream.find("11")
    return at + 1 if at >= 0 else -1


def stub_horizon(p0: float, mult: float, gamma: float, n: int, batch: list[str]) -> tuple[dict[str, Any], list[int]]:
    return design(p0, mult, gamma, n), [first_pair(s) for s in batch]


def stub_shipped(p0: float, batch: list[str]) -> tuple[list[float], list[int]]:
    return [1.0, 2.0, 0.05], [first_pair(s) + 2 if first_pair(s) >= 0 else -1 for s in batch]


def stub_detect(batch: list[str], settings: list[dict[str, Any]]) -> list[list[int]]:
    return [[first_pair(s) for s in batch] for _ in settings]


SMALL: dict[str, Any] = {
    "budgets": (15, 50),
    "count": 24,
    "tuning_count": 12,
    "lifetime_count": 30,
    "horizon_settings": b.horizon_grid()[:3],
    "cusum_settings": lambda name: b.settings_for(name)[:3],
    "workers": 2,
}


def run_stub(seeds: b.Seeds) -> dict[str, Any]:
    return b.suite(stub_horizon, stub_shipped, {name: stub_detect for name in b.RIVALS}, seeds, **SMALL)


def test_both_arms_are_tuned_with_choose_and_tuning_streams_are_never_reported(monkeypatch: pytest.MonkeyPatch) -> None:
    seen: list[tuple[int, str]] = []
    drawn: list[tuple[int, str, float, float, int]] = []
    simulated: list[int] = []
    real_choose = d.choose
    real_streams = d.streams
    real_null = b.null_streams

    def choose(quiet: Any, changed: Any, n: int) -> int:
        seen.append((len(quiet), "choose"))
        return real_choose(quiet, changed, n)

    def streams(kind: str, p0: float, p1: float, n: int, count: int, seed: int) -> list[str]:
        drawn.append((seed, kind, p0, p1, n))
        return real_streams(kind, p0, p1, n, count, seed)

    def null_streams(p0: float, length: int, count: int, key: Any) -> list[str]:
        simulated.append(key[0])
        return real_null(p0, length, count, key)

    monkeypatch.setattr(d, "choose", choose)
    monkeypatch.setattr(d, "streams", streams)
    monkeypatch.setattr(b, "null_streams", null_streams)
    seeds = b.SEEDS["dev"]
    found = run_stub(seeds)
    assert len(seen) == 4 + 4 * 4
    arms = 1 + len(b.RIVALS)
    spots = [(p0, n) for p0 in b.BASES for n in SMALL["budgets"]]
    tuning = [("none", p0, p0, n) for p0, n in spots] + [("sudden", p0, p1, n) for p0, n in spots for p1 in b.RAISED]
    assert sorted(row[1:] for row in drawn if row[0] == seeds.tuning) == sorted(tuning * arms)
    scoring = [row[1:] for row in drawn if row[0] == seeds.scoring]
    cells = [("none", p0, p0, n) for p0, n in spots]
    cells += [(kind, p0, p1, n) for p0, n in spots for kind in d.CHANGES for p1 in b.RAISED]
    assert set(cells) <= set(scoring)
    assert {row[0] for row in drawn} == {seeds.tuning, seeds.scoring}
    assert set(simulated) == {seeds.lifetime}
    assert all(c["kind"] == "none" or "versus" in c for c in found["cells"])


def test_the_detection_verdict() -> None:
    tie: Any = {"win": 0, "tie": 0, "loss": 0, "over budget": 0}
    assert b.verdict_detection({**tie, "win": 41, "tie": 20, "loss": 3}, 0)["pass"]
    assert not b.verdict_detection({**tie, "win": 30, "tie": 24, "loss": 10}, 0)["pass"]
    assert not b.verdict_detection({**tie, "win": 20, "tie": 24, "loss": 20}, 0)["pass"]
    assert not b.verdict_detection({**tie, "win": 41, "tie": 20, "loss": 3}, 1)["pass"]
    assert not b.verdict_detection({**tie, "win": 41, "tie": 20, "loss": 3}, 0, guarantee=False)["pass"]
    assert b.verdict_detection({**tie, "win": 12, "tie": 52, "loss": 0}, 0)["pass"]
    assert b.verdict_detection({**tie, "win": 9, "tie": 55, "loss": 8}, 0)["pass"]
    assert not b.verdict_detection({**tie, "win": 9, "tie": 46, "loss": 9}, 0)["pass"]


def test_the_delay_verdict() -> None:
    tie: Any = {"win": 0, "tie": 0, "loss": 0, "over budget": 0}
    assert b.verdict_delay({**tie, "win": 26, "tie": 12, "loss": 26})["pass"]
    assert not b.verdict_delay({**tie, "win": 25, "tie": 13, "loss": 26})["pass"]


def test_the_guarantee_check_uses_a_one_sided_99_percent_lower_bound() -> None:
    n = 20_000
    assert b.lower_bound(0, n) == 0.0
    low = b.lower_bound(700, n)
    assert 0.031 < low < 0.034
    assert 1 - d.binomial_cdf(699, n, low) == pytest.approx(0.01, abs=1e-5)
    assert b.lifetime_check(low, low, 0.045)
    at_budget = b.lower_bound(1000, n)
    assert 0.045 < at_budget < 0.05
    assert not b.lifetime_check(at_budget, at_budget, 0.045)
    assert not b.lifetime_check(low, low, 0.0465)
    over = b.lower_bound(1200, n)
    assert over > 0.05
    assert not b.lifetime_check(0.0, over, 0.045)
    rows = [
        {"gated": True, "pass": True},
        {"gated": False, "pass": False},
        {"gated": True, "pass": False},
    ]
    verdict = b.verdict_guarantee(rows)
    assert not verdict["pass"] and verdict["designs"] == 2 and verdict["failed"] == 1
    assert b.verdict_guarantee(rows[:2])["pass"]


def test_compare_favours_the_arm_that_detects_and_detects_sooner() -> None:
    n, c, size = 60, 20, 200
    caught, missed, early, late = [c] * size, [-1] * size, [c - 1] * size, [n - 1] * size
    for rival in (missed, early):
        won = b.compare(caught, rival, n, 1)
        assert won["detection"]["difference"] == 1.0 and won["detection"]["outcome"] == "win"
        assert won["delay"]["difference"] == n - c and won["delay"]["outcome"] == "win"
        lost = b.compare(rival, caught, n, 1)
        assert lost["detection"]["outcome"] == lost["delay"]["outcome"] == "loss"
    slower = b.compare(late, caught, n, 1)
    assert slower["detection"]["outcome"] == "tie"
    assert slower["delay"]["difference"] == -(n - 1 - c) and slower["delay"]["outcome"] == "loss"


def test_compare_uses_the_stage_6_bootstrap_with_the_given_seed() -> None:
    lumen = [30 if i % 3 else -1 for i in range(200)]
    rival = [25 if i % 2 else -1 for i in range(200)]
    assert b.compare(lumen, rival, 60, d.SCORING_SEED) == d.compare(lumen, rival, 60)
    assert b.compare(lumen, rival, 60, 1)["delay"]["interval"] != b.compare(lumen, rival, 60, 2)["delay"]["interval"]


def test_counts_read_change_cells_from_50_labels_up() -> None:
    def row(kind: str, n: int, word: str) -> dict[str, Any]:
        return {"kind": kind, "n": n, "versus": {"cusum": {"detection": {"outcome": word}}}}

    cells = [row("sudden", 15, "win"), row("sudden", 50, "win"), row("noisy", 400, "loss"), {"kind": "none", "n": 50}]
    assert b.counts(cells, "cusum", "detection") == {"win": 1, "tie": 0, "loss": 1, "over budget": 0}


@pytest.mark.parametrize("noisy_arm", ["lumen_h", "cusum"])
def test_an_arm_over_budget_marks_its_pairs_and_only_lumen_h_fails_the_verdict(noisy_arm: str) -> None:
    def always(batch: list[str]) -> list[int]:
        return [0 for _ in batch]

    def quiet(batch: list[str]) -> list[int]:
        return [-1 for _ in batch]

    def horizon(p0: float, mult: float, gamma: float, n: int, batch: list[str]) -> tuple[dict[str, Any], list[int]]:
        return design(p0, mult, gamma, n), (always if noisy_arm == "lumen_h" else quiet)(batch)

    def cusum(batch: list[str], settings: list[dict[str, Any]]) -> list[list[int]]:
        return [(always if noisy_arm == "cusum" else quiet)(batch) for _ in settings]

    found = b.suite(horizon, stub_shipped, {"cusum": cusum}, b.SEEDS["dev"], **SMALL)
    change = [c for c in found["cells"] if c["kind"] != "none"]
    assert {c["versus"]["cusum"][m]["outcome"] for c in change for m in ("detection", "delay")} == {"over budget"}
    assert found["verdicts"]["H-D1"]["over budget"] == 2 * len(d.CHANGES) * len(b.RAISED)
    assert found["verdicts"]["H-D1"]["lumen_over_budget"] == (2 if noisy_arm == "lumen_h" else 0)


def test_a_smoke_run_refuses_the_scored_seeds(tmp_path: Path) -> None:
    with pytest.raises(SystemExit):
        b.main(["--monitor", "none", "--out", str(tmp_path), "--smoke", "--seeds", "scored"])
    assert not list(tmp_path.iterdir())


def test_null_streams_are_reproducible() -> None:
    first = b.null_streams(0.1, 50, 20, [1, 2, 3])
    assert first == b.null_streams(0.1, 50, 20, [1, 2, 3])
    assert first != b.null_streams(0.1, 50, 20, [1, 2, 4])
    assert all(len(s) == 50 for s in first)


def test_a_smoke_run_writes_the_expected_file(tmp_path: Path) -> None:
    seeds = b.SEEDS["dev"]
    found = run_stub(seeds)
    b.write(tmp_path, seeds, True, found)
    written = json.loads((tmp_path / "drift-6b.json").read_text())
    assert written["prereg"] == b.PREREG == "docs/prereg/2026-12-22-drift-monitor-6b.md"
    assert written["seeds"] == asdict(seeds)
    assert written["smoke"] is True
    for key in ("tuning", "cells", "tally", "verdicts", "lifetime", "smallest_change"):
        assert key in written
    assert set(written["verdicts"]) == {"H-D1", "H-D2", "H-D3"}
    arms = {row["detector"] for row in written["tuning"]}
    assert arms == {"lumen_h", *b.RIVALS}
    assert len(written["lifetime"]) == 4 + 2
    assert sum(row["gated"] for row in written["lifetime"]) == 2 + 2
    assert {row["horizon"] for row in written["lifetime"]} == {15, 50, 400}
    versus = next(c for c in written["cells"] if c["kind"] != "none")["versus"]
    assert set(versus) == {"shipped", *b.RIVALS}

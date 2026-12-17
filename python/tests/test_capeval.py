import json
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

from lumen_lab.capeval import (
    common,
    compare,
    conformance,
    devtext,
    h2h_adapter,
    h2h_drift,
    h2h_labels,
    h2h_redaction,
    rivals,
    stats,
    verdict,
)
from lumen_lab.learnsim.data import DEFAULT_SHARDS, Claim
from lumen_lab.learnsim.run import check_reproduction
from lumen_lab.paths import ROOT


def test_the_outcome_rule() -> None:
    better = [0.02] * 100
    assert stats.outcome(better, 0.005, 0.05) == stats.BEATS
    assert stats.outcome([-v for v in better], 0.005, 0.05) == stats.TRAILS
    assert stats.outcome([-0.001, 0.0, 0.001] * 30, 0.005, 0.05) == stats.MATCHES
    assert stats.outcome([-0.02, 0.0, 0.02] * 30, 0.005, 0.05) == stats.INCONCLUSIVE


def test_safety_blocks_a_claim_against_a_safe_arm() -> None:
    assert stats.apply_safety(stats.BEATS, False, True) == stats.INCONCLUSIVE
    assert stats.apply_safety(stats.TRAILS, True, False) == stats.INCONCLUSIVE
    assert stats.apply_safety(stats.BEATS, True, False) == stats.BEATS


def test_holm_stops_at_the_first_interval_that_holds_zero() -> None:
    draws = {"a": [1.0] * 100, "b": [-1.0, 1.0] * 50, "c": [1.0] * 999 + [-1.0]}
    levels = stats.holm_levels(draws)
    assert levels["a"] == pytest.approx(0.05 / 9)
    assert levels["c"] == pytest.approx(0.05 / 8)
    assert levels["b"] == pytest.approx(0.05 / 7)
    assert stats.holm_levels({"b": draws["b"], "z": [-1.0, 1.0] * 50})["z"] is None


def test_the_bootstrap_is_deterministic_and_takes_infinite_delays() -> None:
    units = {"s": [(10.0, 40.0), (float("inf"), float("inf")), (5.0, 7.0)]}
    first = stats.paired_draws(units, stats.median, False)
    assert first == stats.paired_draws(units, stats.median, False)
    assert len(first) == stats.DRAWS
    assert stats.interval(first, 0.05)[0] <= stats.interval(first, 0.05)[1]


def test_the_best_rival_is_chosen_on_selection_data_among_safe_arms() -> None:
    arms: list[dict[str, Any]] = [
        {"name": "a", "status": "ok", "value": 9.0, "selection": 1.0},
        {"name": "b", "status": "ok", "value": 1.0, "selection": 2.0},
        {"name": "c", "status": "ok", "value": 99.0, "safe": False},
        {"name": "d", "status": "not run (install)"},
    ]
    best = stats.best_rival(arms, True)
    assert best is not None and best["name"] == "b"


def test_a_missing_interpreter_is_a_rival_not_run(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("CAPEVAL_PY_CLASSIC", raising=False)
    with pytest.raises(rivals.NotRun) as raised:
        rivals.Rival("classic")("labels", {})
    assert rivals.not_run("x", raised.value)["status"] == "not run (install)"


def test_only_the_dataset_read_sees_the_token(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("HF_TOKEN", "t")
    assert "HF_TOKEN" not in rivals.environment("memory")
    assert rivals.environment("devtext")["HF_TOKEN"] == "t"
    assert rivals.environment("memory")["PIP_NO_INDEX"] == "1"


def test_control_tallies_become_single_vote_items() -> None:
    trace: Any = SimpleNamespace(items=[], controls=[{"tp": 2, "fn": 1, "tn": 1, "fp": 0}])
    votes = h2h_labels.votes_of(trace, True)
    assert len(votes) == 4
    assert len({task for task, _, _ in votes}) == 4
    assert sum(said for _, _, said in votes) == 2
    assert h2h_labels.votes_of(trace, False) == []


def test_page_hinkley_alarms_after_a_rise_and_stays_quiet_before() -> None:
    errors = [(i, 0) for i in range(100)] + [(i, 1) for i in range(100, 130)]
    alarms = h2h_drift.page_hinkley(errors, 0.01, 3.0)
    assert alarms and alarms[0] >= 100
    assert h2h_drift.page_hinkley(errors[:100], 0.01, 3.0) == []


def test_a_leak_is_any_surviving_character_of_an_entity() -> None:
    claim = "Ann Lee wrote to bo@x.org today."
    planted = [("name", 0, 7), ("email", 17, 25)]
    found, inside, removed = h2h_redaction.scored(claim, "[NAME] Lee wrote to [EMAIL] today.", planted)
    assert found == [("name", 0), ("email", 1)]
    assert inside == removed


def test_adapter_codes_give_the_mean_balanced_accuracy_over_subsets() -> None:
    codes = [h2h_adapter.code(0, 1, 1), h2h_adapter.code(0, 0, 0), h2h_adapter.code(1, 1, 0), h2h_adapter.code(1, 0, 0)]
    assert h2h_adapter.bacc_of(codes) == pytest.approx(75.0)


def test_synthetic_text_covers_the_pool_and_the_ledger_line_names_the_dev_tier() -> None:
    pool = {"s": [Claim("s", 3, 1, 1, 0.9, 1), Claim("s", 4, 0, 1, 0.9, 1)]}
    assert set(devtext.synthetic(pool)) == {("s", 3), ("s", 4)}
    entry = json.loads(devtext.ledger_line("p", "c"))
    assert entry["tier"] == "dev" and entry["milestone"] == "capability-eval"


def test_the_leak_scan_finds_a_quoted_dataset_row(tmp_path: Path) -> None:
    row = "a long dataset sentence " * 12
    common.write_json(tmp_path / "x.json", {"quoted": row})
    assert common.leaked_rows(tmp_path, [row])
    common.write_json(tmp_path / "x.json", {"quoted": row[:100]})
    assert not common.leaked_rows(tmp_path, [row])


def test_a_pending_check_counts_as_not_built_and_a_failure_wins() -> None:
    pending = conformance.Outcome(conformance.PENDING, "")
    passed = conformance.Outcome(conformance.PASS, "")
    failed = conformance.Outcome(conformance.FAIL, "")
    assert conformance.combine([passed, pending]) == conformance.NOT_BUILT
    assert conformance.combine([pending, failed]) == conformance.FAIL
    assert set(conformance.CHECKS) == {f"C{n}" for n in range(1, 21)}


def lumen_and_rival(identifier: str, lumen: float, rival: float) -> dict[str, Any]:
    units = [(lumen + i / 1000, rival + i / 1000) for i in range(20)]
    return compare.comparison(
        identifier,
        "metric",
        0.01,
        True,
        {"value": lumen, "safe": True},
        [{"name": "other", "status": "ok", "value": rival, "units": units}],
        lambda best: {"s": best["units"]},
    )


def test_the_verdict_is_rendered_from_the_result_files(tmp_path: Path) -> None:
    provenance = {"commit": "abc", "run_id": "1", "smoke": False}
    blocked = compare.blocked("H-G", "not built", "no pack")
    common.write_json(
        tmp_path / "labels.json",
        {"comparisons": [lumen_and_rival("H-B", 0.9, 0.5)], "provenance": provenance},
    )
    common.write_json(tmp_path / "adapter.json", {"comparisons": [blocked], "provenance": provenance})
    checks = {f"C{n}": {"status": conformance.PASS} for n in range(1, 21)}
    checks["C8"] = {"status": conformance.FAIL}
    common.write_json(
        tmp_path / "conformance.json",
        {"checks": checks, "guarded_hashes_unchanged": True, "provenance": provenance},
    )
    text = verdict.run(tmp_path).read_text(encoding="utf-8")
    assert "beats the best free rival on 1 of 9 comparisons" in text
    assert "not run on 8" in text
    assert "Lumen's trusted labels have lower error than the best Crowd-Kit model" in text
    assert "| L0 exact memory | 6.4 | C8 fail | H7 fail | Partly built |" in text
    assert "frozen-set hashes unchanged: yes" in text
    assert "Not measurable here" in text
    assert "SMOKE RUN" not in text


def test_the_none_arm_reproduces_the_shipped_dev_accuracy() -> None:
    found = check_reproduction(ROOT / DEFAULT_SHARDS)

    assert found["passes"]
    assert abs(found["shipped_dev_bacc"] - 68.20) <= 0.1


def test_the_bootstrap_repeats_byte_for_byte() -> None:
    units = {"a": [(1.0, 0.0), (0.0, 1.0), (1.0, 1.0)], "b": [(0.0, 0.0), (1.0, 0.0)]}

    first = stats.paired_draws(units, stats.mean, True)
    second = stats.paired_draws(units, stats.mean, True)

    assert json.dumps(first) == json.dumps(second)


def test_a_rival_is_run_twice_when_the_repeat_check_is_on(monkeypatch: pytest.MonkeyPatch) -> None:
    replies = [{"value": 1, "versions": {"x": "1"}}, {"value": 2, "versions": {"x": "1"}}]
    monkeypatch.setenv(rivals.REPEAT, "1")
    monkeypatch.setattr(rivals.Rival, "once", lambda self, task, request: replies.pop(0))
    monkeypatch.setattr(rivals, "repeats", {})

    reply = rivals.Rival("classic")("labels", {})

    assert reply["value"] == 1
    assert rivals.repeats == {"classic:labels": False}

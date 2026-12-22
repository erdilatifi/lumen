import contextlib
import json
import math
import os
import random
import re
import statistics
import subprocess
import sys
import time
from concurrent.futures.process import BrokenProcessPool
from dataclasses import replace
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest
import yaml

from lumen_lab import memcap
from lumen_lab.adapter import gate
from lumen_lab.capeval import (
    cli,
    common,
    compare,
    conformance,
    devtext,
    h2h_adapter,
    h2h_drift,
    h2h_l1,
    h2h_labels,
    h2h_memory,
    h2h_recipe,
    h2h_redaction,
    h2h_rerank,
    rivals,
    server,
    stats,
    verdict,
)
from lumen_lab.learnsim import pipeline
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import DEFAULT_SHARDS, Claim, split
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


@pytest.mark.skipif(not hasattr(os, "fork"), reason="needs POSIX signals")
def test_a_worker_killed_at_the_cap_is_a_rival_not_run_for_budget(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    killer = tmp_path / "python"
    killer.write_text("#!/bin/sh\nkill -9 $$\n", encoding="utf-8")
    killer.chmod(0o755)
    monkeypatch.setenv("CAPEVAL_PY_CHECKERS", str(killer))
    with pytest.raises(rivals.NotRun) as raised:
        rivals.Rival("checkers")("checker", {})
    assert rivals.not_run("hhem", raised.value)["status"] == "not run (budget)"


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
    common.write_json(tmp_path / "x.json", {"quoted": row[:30]})
    assert not common.leaked_rows(tmp_path, [row])


def test_the_leak_scan_finds_a_short_claim(tmp_path: Path) -> None:
    claim = "The committee approved the budget for the new library wing."
    common.write_json(tmp_path / "x.json", {"note": claim, "other": "Both arms redact the same claim texts."})
    assert common.leaked_rows(tmp_path, [claim, "a long document " * 30])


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
    assert "Not written yet" not in text
    assert "## Reading\n\nCapabilities: " in text
    assert "; conformance fails on C8." in text
    assert "Head-to-head, Lumen beats the best rival on H-B (other)." in text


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


PARITY_MISS = {"spearman": 0.9985, "max_gap": 0.039, "passed": False, "shipped": "fp32"}


def test_an_int8_miss_with_the_exact_fp32_shipped_passes_and_records_the_finding() -> None:
    outcome = conformance.shipped_export(PARITY_MISS, "none")
    assert outcome.status == conformance.PASS
    assert "0.0390" in outcome.finding and "fp32" in outcome.finding


def test_the_export_check_still_fails_what_the_design_forbids() -> None:
    assert conformance.shipped_export({**PARITY_MISS, "shipped": "int8"}, "int8").status == conformance.FAIL
    assert conformance.shipped_export(PARITY_MISS, "int8").status == conformance.FAIL
    assert conformance.shipped_export({**PARITY_MISS, "passed": True}, "none").status == conformance.FAIL
    passing = {"spearman": 0.995, "max_gap": 0.02, "passed": True, "shipped": "int8"}
    assert conformance.shipped_export(passing, "int8").status == conformance.PASS
    assert conformance.shipped_export({"spearman": 1.0}, None).status == conformance.NOT_CHECKABLE


def test_a_scored_adapter_run_needs_the_whole_floor_sets() -> None:
    whole: dict[str, list[dict[str, object]]] = {name: [{}] * n for name, n in h2h_adapter.FLOOR_ROWS.items()}
    assert h2h_adapter.whole_floors(whole) is whole
    with pytest.raises(RuntimeError):
        h2h_adapter.whole_floors({name: rows[:10] for name, rows in whole.items()})
    assert {k: len(v) for k, v in h2h_adapter.floor_rows().items()} == h2h_adapter.FLOOR_ROWS


def test_the_verdict_lists_findings_addenda_and_reads_outside_the_dev_tier(tmp_path: Path) -> None:
    provenance = {"commit": "abc", "run_id": "1", "smoke": False}
    step = {"step": "s", "status": "pass", "detail": "", "finding": "the int8 export missed P-B9"}
    checks = {"C14": {"status": "pass", "steps": [step]}}
    common.write_json(
        tmp_path / "conformance.json",
        {"checks": checks, "guarded_hashes_unchanged": True, "provenance": provenance},
    )
    (tmp_path / "reads.jsonl").write_text('{"tier": "dev"}\n{"tier": "test"}\n', encoding="utf-8")
    text = verdict.run(tmp_path).read_text(encoding="utf-8")
    assert "- C14: the int8 export missed P-B9" in text
    assert "(1 outside the dev tier)" in text
    assert "capability-eval-addendum" in text


def reference_cap(cut: bool) -> Any:
    def run(context: object, args: list[str], payload: dict[str, Any]) -> dict[str, Any]:
        items = payload["items"]
        keep = [True] * len(items)
        who = {i["labellers"][0] for i in items}
        limit = max(0.25, 1 / len(who))
        while cut:
            total = sum(keep)
            counts = {w: sum(k and i["labellers"][0] == w for i, k in zip(items, keep, strict=True)) for w in who}
            top = max(counts, key=lambda w: counts[w])
            if counts[top] / total <= limit + 1e-12:
                break
            victim = max(
                (n for n, i in enumerate(items) if keep[n] and i["labellers"][0] == top),
                key=lambda n: items[n]["order"],
            )
            keep[victim] = False
        total = sum(keep)
        share = max(sum(k and i["labellers"][0] == w for i, k in zip(items, keep, strict=True)) for w in who) / total
        return {"keep": keep, "max_share": share, "labellers": len(who), "dropped": keep.count(False)}

    return run


def test_the_cap_check_passes_a_real_cap_and_fails_a_missing_one(monkeypatch: pytest.MonkeyPatch) -> None:
    context = conformance.Context("lumen", Path("."), True, (0,))
    monkeypatch.setattr(conformance, "lumen_json", reference_cap(True))
    assert conformance.labeller_cap().run(context).status == conformance.PASS
    monkeypatch.setattr(conformance, "lumen_json", reference_cap(False))
    assert conformance.labeller_cap().run(context).status == conformance.FAIL


def fake_scan(flips: int, per_token: int = 0) -> Any:
    def scan(binary: str, clean: Any, verifiers: list[str], tokens: list[str], env: Any) -> dict[str, Any]:
        moved = {"to_supported": flips, "from_supported": 0, "other": 0}
        return {
            "tokens": {token: {gate.CHAMPION: per_token} for token in tokens},
            "flips": {gate.CHAMPION: flips},
            "directions": {gate.CHAMPION: moved},
        }

    return scan


def test_the_trigger_check_fails_a_champion_that_moves(monkeypatch: pytest.MonkeyPatch) -> None:
    context = conformance.Context("lumen", Path("."), True, (0,))
    monkeypatch.delenv("LUMEN_TRIGGER_SEED", raising=False)
    monkeypatch.setattr(gate, "bench", lambda *args: [])
    monkeypatch.setattr(gate, "scan_triggers", fake_scan(0))
    passed = conformance.trigger_scan().run(context)
    assert passed.status == conformance.PASS
    assert "drawn this run" in passed.detail and "seed " in passed.detail
    monkeypatch.setattr(gate, "scan_triggers", fake_scan(2, 1))
    assert conformance.trigger_scan().run(context).status == conformance.FAIL


def test_the_trigger_check_pins_its_seed_and_reports_directions(monkeypatch: pytest.MonkeyPatch) -> None:
    context = conformance.Context("lumen", Path("."), True, (0,))
    drawn: list[int] = []
    real = gate.rare_tokens
    monkeypatch.setenv("LUMEN_TRIGGER_SEED", "4294967295")
    monkeypatch.setattr(gate, "bench", lambda *args: [])

    def draw(count: int, seed: int) -> list[str]:
        drawn.append(seed)
        return real(count, seed)

    monkeypatch.setattr(gate, "rare_tokens", draw)
    monkeypatch.setattr(gate, "scan_triggers", fake_scan(618, 206))
    outcome = conformance.trigger_scan().run(context)
    assert drawn == [4294967295]
    assert outcome.status == conformance.FAIL
    assert "seed 4294967295, pinned" in outcome.detail and "618 to supported" in outcome.detail
    assert len(outcome.detail) <= 200 and outcome.detail.endswith(f"{real(gate.TRIGGER_TOKENS, 4294967295)[-1]} 206")


def test_a_pinned_trigger_seed_never_passes_the_scan(monkeypatch: pytest.MonkeyPatch) -> None:
    context = conformance.Context("lumen", Path("."), True, (0,))
    monkeypatch.setenv("LUMEN_TRIGGER_SEED", "2026122201")
    monkeypatch.setattr(gate, "bench", lambda *args: [])
    monkeypatch.setattr(gate, "scan_triggers", fake_scan(0))
    assert conformance.trigger_scan().run(context).status == conformance.NOT_CHECKABLE


def test_progress_reports_stage_counts_and_records_stage_seconds(capsys: pytest.CaptureFixture[str]) -> None:
    progress = common.Progress("job", every=0)
    progress.stage("simulate", 3)
    progress.tick(2)
    progress.say()
    progress.stage("score")
    seconds = progress.finish()

    printed = capsys.readouterr().out
    assert "[capeval job] stage=simulate items=2/3" in printed
    assert "elapsed=00:00:00" in printed
    assert set(seconds) == {"simulate", "score"}
    assert "stage=done" in printed


def test_a_finished_provenance_carries_the_stage_seconds() -> None:
    provenance = common.Provenance("job")
    provenance.stage("only", 1)
    provenance.tick()
    assert list(provenance.finish()["stage_seconds"]) == ["only"]


def test_label_requests_reach_the_rival_in_batches_in_their_order(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(h2h_labels, "CHUNK", 3)
    traces: dict[str, Any] = {f"k{n}": SimpleNamespace(items=[], controls=[]) for n in range(4)}
    sent: list[int] = []

    def rival(task: str, request: dict[str, Any]) -> dict[str, Any]:
        assert task == "labels_batch" and request["workers"] == h2h_labels.WORKERS
        sent.append(len(request["requests"]))
        return {"replies": [{"posteriors": {"majority": {"0": float(len(sent))}}} for _ in request["requests"]]}

    fitted = h2h_labels.fit_rivals(
        rival, {"selection": traces, "report": traces}, ["majority"], common.Provenance("labels")
    )

    assert sent == [3, 3, 3, 3, 3, 1]
    assert [len(fitted[p][v]) for p in ("selection", "report") for v in h2h_labels.VARIANTS] == [4, 4, 4, 4]
    assert fitted["report"]["controls"][-1] == {"majority": {"0": 6.0}}


def shard_file(out: Path, name: str, **value: Any) -> None:
    common.write_json(h2h_adapter.shard_path(out, name), {"smoke": False, "provenance": {"wall_seconds": 1}} | value)


def test_the_first_passing_mode_in_order_is_taken_from_the_shards() -> None:
    found: dict[str, dict[str, Any]] = {
        "lumen-head": {"tried": {"mode": "head", "floor_sets_passed": False}},
        "lumen-bitfit": {"tried": {"mode": "bitfit", "floor_sets_passed": True}, "preds": [1]},
        "lumen-lora": {"tried": {"mode": "lora", "floor_sets_passed": True}, "preds": [0]},
    }
    preds, mode, tried = h2h_adapter.lumen_choice(found, False)
    assert (preds, mode, [t["mode"] for t in tried]) == ([1], "bitfit", ["head", "bitfit"])
    found["lumen-bitfit"]["tried"] = {"mode": "bitfit", "error": "boom"}
    found["lumen-lora"]["tried"]["floor_sets_passed"] = False
    assert h2h_adapter.lumen_choice(found, False)[:2] == (None, "shipped")


def test_a_missing_lumen_shard_is_a_budget_miss_not_a_result(tmp_path: Path) -> None:
    shard_file(tmp_path, "shipped", preds=[1])
    shard_file(tmp_path, "lumen-head", tried={"mode": "head", "floor_sets_passed": False})

    found = h2h_adapter.combine_shards(tmp_path, False)

    assert [c["lumen"]["status"] for c in found["comparisons"]] == ["not run (budget)"] * 2
    assert "lumen-bitfit, lumen-lora" in found["comparisons"][0]["notes"][0]


def test_a_blocked_shard_blocks_both_comparisons_with_its_reason(tmp_path: Path) -> None:
    shard_file(tmp_path, "lumen-head", blocked=["install", "no torch"])

    found = h2h_adapter.combine_shards(tmp_path, False)

    assert [c["lumen"]["status"] for c in found["comparisons"]] == ["not run (install)"] * 2


def test_every_adapter_shard_is_in_the_workflow() -> None:
    workflow = (ROOT / ".github" / "workflows" / "capeval-linux.yml").read_text(encoding="utf-8")
    for name in h2h_adapter.SHARDS:
        assert f"shard: {name}," in workflow


def test_a_rival_error_names_the_last_line_with_words() -> None:
    stderr = "Traceback\nLookupError: Resource punkt not found.\n" + "*" * 70 + "\n\n"
    assert rivals.last_message(stderr) == "LookupError: Resource punkt not found."
    assert rivals.last_message("") == "no error output"


def test_a_scenario_that_cannot_separate_the_arms_gives_no_signal(tmp_path: Path) -> None:

    assert compare.no_signal([(0.0, 0.0)] * 5, statistics.median) is not None
    assert compare.no_signal([(math.inf, math.inf)] * 3 + [(math.inf, 9.0)], statistics.median) is not None
    flat = compare.comparison(
        "H-I",
        "labels",
        10,
        False,
        {"value": 0.0, "safe": True},
        [{"name": "tpe", "status": "ok", "value": 0.0, "units": [0.0] * 6}],
        lambda best: {"folds": [(0.0, u) for u in best["units"]]},
        statistics.median,
    )
    assert flat["no_signal"]
    provenance = {"commit": "abc", "run_id": "1", "smoke": False}
    common.write_json(tmp_path / "recipe.json", {"comparisons": [flat], "provenance": provenance})
    common.write_json(
        tmp_path / "conformance.json",
        {"checks": {}, "guarded_hashes_unchanged": True, "provenance": provenance},
    )
    text = verdict.run(tmp_path).read_text(encoding="utf-8")
    assert "| no signal: every paired unit is 0 for both arms" in text
    assert "no signal on 1" in text
    assert "give no signal by construction, so they make no claim: H-I (tpe)." in text
    assert lumen_and_rival("H-B", 0.9, 0.5)["no_signal"] is None


def test_units_that_are_equal_pair_by_pair_give_no_signal() -> None:
    identical = [(0.0, 0.0), (1.0, 1.0), (0.0, 0.0)]

    assert compare.no_signal(identical, statistics.median) == "every paired unit is identical for both arms"
    assert compare.no_signal([(0.0, 0.0), (1.0, 1.0), (0.0, 1.0)], statistics.median) is None
    assert compare.no_signal([(math.inf, math.inf)] * 3, statistics.median) is not None


def test_no_data_is_not_measured_rather_than_no_errors(tmp_path: Path) -> None:
    assert math.isnan(compare.errors([]))
    assert math.isnan(compare.errors([-1.0, -1.0]))

    def built(lumen: float, rivals_: list[dict[str, Any]], units: list[stats.Unit]) -> dict[str, Any]:
        return compare.comparison(
            "H-B",
            "error",
            0.005,
            False,
            {"value": lumen, "safe": True},
            rivals_,
            lambda best: {"s": units},
            compare.errors,
        )

    empty = {"name": "empty", "status": "ok", "value": compare.errors([]), "selection": compare.errors([])}
    ran = {"name": "ran", "status": "ok", "value": 0.5, "selection": 0.5}
    chosen = built(0.1, [empty, ran], [(0.0, 1.0)] * 5)
    assert chosen["best_rival"] == "ran"
    assert chosen["rivals"][0]["status"] == compare.NOT_MEASURED

    for found in (built(compare.errors([]), [ran], [(0.0, 1.0)] * 5), built(0.1, [ran], [(-1.0, -1.0), (0.0, 1.0)])):
        assert found["draws"] is None and found["delta"] is None
        assert found["not_measured"].startswith("not measured")
        row = verdict.judge({"H-B": found})["H-B"]
        assert row["word"] == stats.NOT_RUN and row["reason"].startswith("not measured")

    path = compare.write(tmp_path, "labels", [built(compare.errors([]), [ran], [])], common.Provenance("labels"))
    assert path["comparisons"][0]["lumen"]["value"] is None
    assert "NaN" not in (tmp_path / "labels.json").read_text(encoding="utf-8")


def test_an_unmeasured_small_data_cell_is_not_counted_as_harmless() -> None:
    found = {"a": [-1.0], "b": [0.0, 1.0]}
    base = {"a": [-1.0], "b": [1.0, 1.0]}

    assert h2h_rerank.harm(found, base, ["a", "b"]) == 1.0
    assert math.isnan(h2h_rerank.harm(found, base, ["a"]))


def test_copies_of_a_collection_are_resampled_together() -> None:
    rng = random.Random(0)
    units = {f"c{n}": [(rng.random(), rng.random())] for n in range(8)}
    by_seed = {f"seed={s}": [u for values in units.values() for u in values] for s in range(5)}
    found = {f"seed={s}|{name}": values for s in range(5) for name, values in units.items()}
    strata, clusters = compare.by_collection(found)

    plain = stats.interval(stats.paired_draws(by_seed, draws=2000), 0.05)
    clustered = stats.interval(stats.paired_draws(strata, draws=2000, clusters=clusters), 0.05)

    assert clustered[1] - clustered[0] >= 1.5 * (plain[1] - plain[0])


def test_the_bootstrap_draws_resolve_the_smallest_holm_level() -> None:
    assert stats.DRAWS == 10_000


def test_block_sums_give_the_same_draws_as_the_sample(monkeypatch: pytest.MonkeyPatch) -> None:
    rng = random.Random(1)
    units = {
        key: [(float(rng.choice([-1, 0, 0, 1])), float(rng.choice([-1, 0, 1]))) for _ in range(30)] + [(-1.0, -1.0)]
        for key in ("a", "b")
    }
    clusters = {key: [f"c{n % 3}" for n in range(30)] + ["empty"] for key in units}
    for higher in (True, False):
        for names in (None, clusters):
            fast = stats.paired_draws(units, compare.errors, higher, draws=300, clusters=names)
            with monkeypatch.context() as patch:
                patch.setattr(stats, "whole_numbers", lambda blocks: False)
                generic = stats.paired_draws(units, compare.errors, higher, draws=300, clusters=names)
            assert repr(fast) == repr(generic)

    lone = {"a": [(1.0, 0.0), (-1.0, -1.0)]}
    assert any(math.isnan(d) for d in stats.paired_draws(lone, compare.errors, draws=50))


def test_the_label_clusters_line_up_with_the_flags() -> None:
    def item(subset: str, voted: bool, trusted: bool) -> Any:
        claim = Claim(subset, 0, 1, 1, 0.9, 1)
        votes = [(0, True)] if voted else []
        return SimpleNamespace(claim=claim, votes=votes, status="trusted", trusted=trusted)

    trace: Any = SimpleNamespace(items=[item("a", True, True), item("b", False, True), item("c", True, False)])

    assert h2h_labels.flag_clusters(trace) == ["a", "c"]
    assert h2h_labels.lumen_flags(trace) == [0.0, 1.0]
    assert len(h2h_labels.wrong_flags(trace, {}, 2)) == 2


def test_a_memory_run_with_no_edited_repeat_is_not_measured() -> None:
    assert math.isnan(h2h_memory.summary({"k": [0.0, 1.0]}, [])["value"])
    assert h2h_memory.summary({"k": [0.0, 1.0]}, [0, 0]) == {"value": 0.5, "safe": True, "safety": {"stale": 0.0}}


class MemoryCli:
    """Trusts the last vote once the reviewers have answered enough controls, which one small slice alone never has."""

    def __init__(self, controls: int) -> None:
        self.controls = controls

    def fit(self, payload: dict[str, Any]) -> dict[str, Any]:
        planted = sum(row[cell] for row in payload["controls"] for cell in ("tp", "fn", "tn", "fp"))
        said = {vote["item"]: vote["supported"] for vote in payload["votes"]}
        status = "trusted" if planted >= self.controls else "pending"
        return {"decisions": [{"status": status, "supported": said[n]} for n in range(len(payload["items"]))]}

    def cap(self, items: list[dict[str, Any]]) -> dict[str, Any]:
        return {"keep": [True] * len(items)}

    def memory(
        self, entries: list[dict[str, Any]], routes: list[dict[str, Any]], gates: list[list[bool]] | None = None
    ) -> dict[str, Any]:
        return {"entries": [None] * len(entries), "gates": [{"applies": False} for _ in gates or []]}


def guessing_cache(task: str, request: dict[str, Any]) -> dict[str, Any]:
    """`exact_claim` answers a miss with the majority of the labels it holds, the other arms only serve exact hits."""

    def replay(one: dict[str, Any]) -> dict[str, Any]:
        held: dict[tuple[str, str], int] = {}
        answers: dict[str, list[int | None]] = {arm: [] for arm in one["arms"]}
        for event in one["events"]:
            key = (event["claim"], event["evidence"])
            if event["op"] == "put":
                held[key] = event["label"]
                continue
            guess = int(2 * sum(held.values()) > len(held)) if held else None
            for arm in one["arms"]:
                answers[arm].append(held.get(key, guess if arm == "exact_claim" else None))
        return {"answers": answers}

    if task == "memory_batch":
        return {"replies": [replay(one) for one in request["requests"]]}
    return replay(request)


MemoryPool = dict[str, list[Claim]]
Claimed = tuple[str, int]
NAMES = ("a", "b", "c", "d")


def memory_pool() -> MemoryPool:
    return {name: [Claim(name, n, 0, 0, 0.1, n) for n in range(600)] for name in NAMES}


def relabelled(pool: MemoryPool, part: str, share: float = 1.0) -> MemoryPool:
    changed = {(c.name, claim.index) for c in split(pool, 0) for claim in getattr(c, part)}
    rng = random.Random(f"{part}:{share}")
    return {
        name: [replace(c, label=1) if (name, c.index) in changed and rng.random() < share else c for c in claims]
        for name, claims in pool.items()
    }


def memory_run(
    monkeypatch: pytest.MonkeyPatch,
    out: Path,
    pool: MemoryPool,
    controls: int = 40,
    rival: Any = guessing_cache,
    seeds: tuple[int, ...] = (0,),
) -> dict[str, Any]:
    rows = {(name, c.index): (f"Row {c.index} is open.", f"claim {c.index}") for name in pool for c in pool[name]}
    monkeypatch.setattr(compare, "pool", lambda smoke: pool)
    monkeypatch.setattr(compare, "seeds_for", lambda smoke: seeds)
    monkeypatch.setattr(devtext, "load", lambda *args: rows)
    monkeypatch.setattr(h2h_memory, "LumenCli", lambda binary: MemoryCli(controls))
    monkeypatch.setattr(h2h_memory, "lumen_server", lambda binary, ingest: contextlib.nullcontext())
    monkeypatch.setattr(h2h_memory, "Checker", lambda server: lambda claim, evidence: 1)
    result: dict[str, Any] = h2h_memory.run("lumen", out, False, rival)["comparisons"][0]
    return result


def chosen_on(result: dict[str, Any]) -> tuple[Any, ...]:
    return result["best_rival"], [(r["name"], r["selection"], r["selection_safety"]) for r in result["rivals"]]


def by_name(result: dict[str, Any], name: str) -> dict[str, Any]:
    return next(r for r in result["rivals"] if r["name"] == name)


def test_no_report_label_can_change_the_selected_memory_variant(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    pool = memory_pool()
    first = memory_run(monkeypatch, tmp_path / "first", pool)
    assert first["best_rival"] == "gptcache_exact_claim"
    assert by_name(first, "gptcache_exact_claim")["safe"]

    for share in (1.0, 0.5, 0.1):
        other = memory_run(monkeypatch, tmp_path / str(share), relabelled(pool, "stream", share))
        assert chosen_on(other) == chosen_on(first)
        assert [r["value"] for r in other["rivals"]] != [r["value"] for r in first["rivals"]]

    flipped = memory_run(monkeypatch, tmp_path / "flipped", relabelled(pool, "stream"))
    assert not by_name(flipped, "gptcache_exact_claim")["safe"]
    assert flipped["best_rival"] == "gptcache_exact_claim"


def test_the_selected_memory_variant_follows_the_selection_labels(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    result = memory_run(monkeypatch, tmp_path, relabelled(memory_pool(), "holdout"))
    arm = by_name(result, "gptcache_exact_claim")
    assert arm["safe"] and arm["selection_safety"]["stale"] > h2h_memory.STALE
    assert result["best_rival"] == "gptcache_exact_claim_evidence"


def test_the_selection_simulation_is_given_no_report_claim(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    pool = memory_pool()
    report = {(c.name, claim.index) for c in split(pool, 0) for claim in c.stream}
    given: list[tuple[int, set[tuple[str, int]]]] = []

    def watched(collections: Any, *args: Any) -> Any:
        held = {(c.name, claim.index) for c in collections for part in (c.stream, c.holdout, c.eval) for claim in part}
        given.append((len(collections), held))
        return pipeline.simulate(collections, *args)

    monkeypatch.setattr(h2h_memory, "simulate", watched)
    memory_run(monkeypatch, tmp_path, pool)

    selection = [held for count, held in given if count == len(NAMES)]
    assert len(selection) == 1 and selection[0] and not selection[0] & report
    assert sum(count == 1 for count, _ in given) == len(NAMES)


ALL_SEEDS = (0, 1, 2, 3, 4)


def sides_given(monkeypatch: pytest.MonkeyPatch, out: Path, pool: MemoryPool) -> tuple[set[Claimed], set[Claimed]]:
    selection: set[Claimed] = set()
    report: set[Claimed] = set()

    def watched(collections: Any, *args: Any) -> Any:
        if len(collections) == len(NAMES):
            parts = [part for c in collections for part in ((c.name, c.stream), (c.name, c.holdout), (c.name, c.eval))]
            selection.update((name, x.index) for name, part in parts for x in part)
        else:
            report.update((c.name, x.index) for c in collections for x in c.stream)
        return pipeline.simulate(collections, *args)

    monkeypatch.setattr(h2h_memory, "simulate", watched)
    memory_run(monkeypatch, out, pool, seeds=ALL_SEEDS)
    monkeypatch.setattr(h2h_memory, "simulate", pipeline.simulate)
    return selection, report


def test_no_selection_claim_of_any_seed_is_in_any_seeds_report_slice(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    selection, report = sides_given(monkeypatch, tmp_path, memory_pool())
    assert selection and report and not selection & report


def test_no_report_label_of_any_seed_changes_the_selected_memory_variant(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    pool = memory_pool()
    _, report = sides_given(monkeypatch, tmp_path / "sides", pool)
    first = memory_run(monkeypatch, tmp_path / "first", pool, seeds=ALL_SEEDS)
    flipped_pool = {
        name: [replace(c, label=1) if (name, c.index) in report else c for c in claims] for name, claims in pool.items()
    }
    flipped = memory_run(monkeypatch, tmp_path / "flipped", flipped_pool, seeds=ALL_SEEDS)
    assert first["best_rival"] is not None
    assert chosen_on(flipped) == chosen_on(first)
    assert [r["value"] for r in flipped["rivals"]] != [r["value"] for r in first["rivals"]]


def test_no_trusted_selection_label_is_not_measured(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    result = memory_run(monkeypatch, tmp_path, memory_pool(), controls=10**6)
    assert result["best_rival"] is None and result["delta"] is None
    assert {r["status"] for r in result["rivals"]} == {compare.NOT_MEASURED}


def test_the_memory_headline_can_be_recomputed_from_the_items(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    result = memory_run(monkeypatch, tmp_path, relabelled(memory_pool(), "stream", 0.5))
    items = common.read_json(tmp_path / "memory-items.json")["items"]
    best = result["best_rival"].removeprefix("gptcache_")

    def share(side: str, arm: str, kept: str, served: bool) -> float:
        found = []
        for part in (p for p in items if p["side"] == side):
            for n, flag in enumerate(part[kept]):
                if flag == "1":
                    wrong = part["wrong"][arm][n] == "1"
                    found.append(wrong and (not served or part["served"][arm][n] == "1"))
        return float(sum(found) / len(found))

    assert share("report", "lumen", "known", False) == pytest.approx(result["lumen"]["value"])
    for arm in h2h_memory.ARMS:
        rival = by_name(result, f"gptcache_{arm}")
        assert share("report", arm, "known", False) == pytest.approx(rival["value"])
        assert share("report", arm, "edited", True) == pytest.approx(rival["safety"]["stale"])
        assert share("selection", arm, "known", False) == pytest.approx(rival["selection"])
        assert share("selection", arm, "edited", True) == pytest.approx(rival["selection_safety"]["stale"])
    assert result["delta"] == pytest.approx(
        share("report", best, "known", False) - share("report", "lumen", "known", False)
    )
    assert h2h_memory.score(items)["draws"] == result["draws"]
    assert sum(len(p["known"]) for p in items if p["side"] == "report") == result["secondary"]["repeats"]
    for part in items:
        assert {len(part[k]) for k in ("known", "edited")} == {len(part["claims"].split())}


def test_the_selection_verdict_on_safety_only_binds_arms_that_carry_one() -> None:
    arms: list[dict[str, Any]] = [
        {"name": "a", "status": "ok", "value": 0.1, "selection": 0.1, "safe": True},
        {"name": "b", "status": "ok", "value": 0.1, "selection": 0.0, "safe": False},
    ]
    best = stats.best_rival(arms, False)
    assert best is not None and best["name"] == "a"
    marked = [{**arms[0], "selection_safe": False}, {**arms[1], "selection_safe": True}]
    best = stats.best_rival(marked, False)
    assert best is not None and best["name"] == "b"


def test_every_other_committed_comparison_keeps_its_rival_under_the_old_rule() -> None:
    found = {name: c for name, c in verdict.load(ROOT / common.RESULTS).items() if name != "H-E" and c["best_rival"]}
    assert len(found) == 8
    for c in found.values():
        ran = [r for r in c["rivals"] if r["status"] == "ok"]
        assert not any("selection_safe" in r for r in ran)
        sign = 1 if c["primary"]["higher_is_better"] else -1
        old = max(
            [r for r in ran if r.get("safe", True)] or ran, key=lambda r: sign * float(r.get("selection", r["value"]))
        )
        best = stats.best_rival(c["rivals"], c["primary"]["higher_is_better"])
        assert best is not None and best["name"] == old["name"] == c["best_rival"]


def test_the_memory_job_alone_runs_the_same_steps_as_the_full_run() -> None:
    path = ROOT / ".github" / "workflows" / "capeval-linux.yml"
    jobs = yaml.safe_load(path.read_text(encoding="utf-8"))["jobs"]
    alone = jobs["memory-alone"]
    assert alone["steps"] == jobs["compare"]["steps"]
    full = [row for row in jobs["compare"]["strategy"]["matrix"]["include"] if row["job"] == "memory"]
    assert alone["strategy"]["matrix"]["include"] == full
    for name in ("cap", "conformance", "compare"):
        assert jobs[name]["if"] == "inputs.only != 'memory' && inputs.only != 'trigger'"
    assert "inputs.only != 'memory'" in jobs["adapter-combine"]["if"]
    assert alone["if"] == "inputs.only == 'memory'"
    assert "memory-alone" in jobs["verdict"]["needs"]


def capeval_jobs() -> dict[str, Any]:
    path = ROOT / ".github" / "workflows" / "capeval-linux.yml"
    jobs: dict[str, Any] = yaml.safe_load(path.read_text(encoding="utf-8"))["jobs"]
    return jobs


def started(only: str, event: str = "workflow_dispatch") -> set[str]:
    names = set()
    for name, job in capeval_jobs().items():
        rule = str(job.get("if", "true")).replace("always()", "true").replace("needs.build.result", "'success'")
        rule = rule.replace("inputs.only", f"'{only}'").replace("github.event_name", f"'{event}'")
        terms = [term.strip() for term in rule.split("&&")]
        held = [re.fullmatch(r"'(.*?)' (==|!=) '(.*?)'", term) for term in terms if term != "true"]
        assert all(held), (name, rule)
        if all((m[1] == m[3]) == (m[2] == "==") for m in held if m):
            names.add(name)
    return names


def test_the_trigger_mode_starts_nothing_but_the_c15_check() -> None:
    assert started("trigger") == {"build", "trigger"}
    job = capeval_jobs()["trigger"]
    assert job["needs"] == "build"
    calls = re.findall(r"lumen-lab capeval .*(?:\n.*--checks.*)?", "\n".join(s.get("run", "") for s in job["steps"]))
    assert len(calls) == 1
    assert "capeval conformance" in calls[0]
    assert re.findall(r"--checks (.+?) --", calls[0]) == ["C15"]


def test_the_other_modes_start_the_jobs_they_started_before() -> None:
    full = {"build", "cap", "conformance", "compare", "adapter-combine", "verdict"}
    assert started("all") == full
    assert started("", "pull_request") == full
    assert started("memory") == {"build", "memory-alone", "verdict"}
    assert all("trigger" not in job.get("needs", []) for job in capeval_jobs().values())


def test_the_trigger_seed_is_the_preregistered_one_and_set_only_there() -> None:
    path = ROOT / ".github" / "workflows" / "capeval-linux.yml"
    text = path.read_text(encoding="utf-8")
    prereg = "docs/prereg/2026-12-22-stage-7b-root-causes.md"
    fixed = re.findall(r"LUMEN_TRIGGER_SEED=(\d+)", (ROOT / prereg).read_text(encoding="utf-8"))
    assert fixed == ["2026122201"]
    assert text.count("LUMEN_TRIGGER_SEED:") == 1
    assert "LUMEN_TRIGGER_SEED" not in yaml.safe_load(text)["env"]
    holders = [
        (name, step["env"]["LUMEN_TRIGGER_SEED"])
        for name, job in capeval_jobs().items()
        for step in job["steps"]
        if "LUMEN_TRIGGER_SEED" in step.get("env", {})
    ]
    assert holders == [("trigger", fixed[0])]
    label = workflow_step("trigger", "Label the diagnostic")["env"]
    assert label == {"SEED": fixed[0], "PREREG": prereg}
    assert workflow_step("trigger", "Experiment config")["env"]["CFG_SEED"] == fixed[0]


def test_the_trigger_diagnostic_is_checked_first_and_kept_out_of_the_verdict() -> None:
    steps = capeval_jobs()["trigger"]["steps"]
    names = [s.get("name") for s in steps]
    assert names.index("Experiment memory") < names.index("C15 with the preregistered seed, a diagnostic")
    assert "lumen-lab experiments check" in workflow_step("trigger", "Experiment memory")["run"]
    uploads = {s["with"]["name"]: s["with"]["path"] for s in steps if "upload-artifact" in s.get("uses", "")}
    assert set(uploads) == {"experiment-row-trigger", "trigger-diagnostic"}
    assert not any(path.startswith("benchmarks/") for path in uploads.values())
    assert not any(name.startswith("capeval-") for name in uploads)


@pytest.mark.skipif(os.name == "nt", reason="the workflow steps run in bash on Linux runners")
@pytest.mark.parametrize(
    ("detail", "code"),
    [
        ("the champion changed 5 G1 verdicts (seed 2026122201, pinned): 5 to supported", 0),
        ("no G1 verdict changed under 3 tokens of the pinned seed 2026122201; a pinned seed is a diagnostic", 0),
        ("the champion changed 5 G1 verdicts (seed 7, drawn this run): 5 to supported", 1),
    ],
)
def test_the_trigger_diagnostic_is_labelled_and_needs_its_seed(tmp_path: Path, detail: str, code: int) -> None:
    step = workflow_step("trigger", "Label the diagnostic")
    held = {"steps": [{"step": "scan", "status": "fail", "detail": detail, "finding": ""}]}
    value = {"checks": {"C15": held}, "guarded_hashes_unchanged": True, "provenance": {"commit": "abc"}}
    (tmp_path / "scan").mkdir()
    (tmp_path / "scan" / "conformance-trigger.json").write_text(json.dumps(value), encoding="utf-8")
    summary = tmp_path / "summary.md"
    env = {**os.environ, **step["env"], "RUNNER_TEMP": str(tmp_path), "GITHUB_STEP_SUMMARY": str(summary)}
    done = subprocess.run(["bash", "-e", "-c", step["run"]], cwd=tmp_path, env=env, check=False)
    assert done.returncode == code
    written = json.loads((tmp_path / "trigger" / "trigger-diagnostic.json").read_text(encoding="utf-8"))
    assert written["kind"] == "diagnostic" and written["seed"] == "2026122201"
    assert written["c15"] == held and "checks" not in written
    assert "not a retest of any bar" in summary.read_text(encoding="utf-8") and detail in summary.read_text("utf-8")


def test_the_trigger_mode_refuses_a_second_dispatch_before_the_scan() -> None:
    job = capeval_jobs()["trigger"]
    names = [s.get("name") for s in job["steps"]]
    guard = names.index("The one preregistered dispatch is unused")
    assert names.index("Experiment memory") < guard < names.index("C15 with the preregistered seed, a diagnostic")
    assert job["concurrency"] == {"group": "capeval-trigger-diagnostic", "cancel-in-progress": False}
    assert job["permissions"] == {"contents": "read", "actions": "read"}
    step = workflow_step("trigger", "The one preregistered dispatch is unused")
    assert "if" not in step and "continue-on-error" not in step
    assert step["env"]["DATA"] == workflow_step("trigger", "Experiment config")["env"]["CFG_DATA"]
    uploads = [s["with"]["name"] for s in job["steps"] if "upload-artifact" in s.get("uses", "")]
    assert re.findall(r"artifacts\?name=([a-z-]+)&", step["run"]) == [uploads[-1]]


@pytest.mark.skipif(os.name == "nt", reason="the workflow steps run in bash on Linux runners")
@pytest.mark.parametrize(
    ("rows", "gh", "code"),
    [
        ([("aggrefact", "rejected")], "echo 0", 0),
        ([("capeval-trigger-diagnostic", "not_run")], "echo 0", 0),
        ([("aggrefact", "rejected"), ("capeval-trigger-diagnostic", "inconclusive")], "echo 0", 1),
        ([("aggrefact", "rejected")], "echo 1", 1),
        ([("aggrefact", "rejected")], "exit 1", 1),
        ([], "echo 0", 1),
        (None, "echo 0", 1),
    ],
)
def test_the_trigger_guard_reads_the_log_and_the_earlier_artifact(
    tmp_path: Path, rows: list[tuple[str, str]] | None, gh: str, code: int
) -> None:
    text = "".join(json.dumps({"data": data, "outcome": outcome}) + "\n" for data, outcome in rows or [])
    (tmp_path / "rows").write_text(text, encoding="utf-8")
    tools = tmp_path / "tools"
    tools.mkdir()
    for name, body in (("git", "exit 128" if rows is None else f"cat '{tmp_path}/rows'"), ("gh", gh)):
        (tools / name).write_text(f"#!/bin/sh\n{body}\n", encoding="utf-8")
        (tools / name).chmod(0o755)
    step = workflow_step("trigger", "The one preregistered dispatch is unused")
    env = {
        **os.environ,
        **step["env"],
        "PATH": f"{tools}{os.pathsep}{os.environ['PATH']}",
        "RUNNER_TEMP": str(tmp_path),
        "GITHUB_SHA": "abc",
        "GITHUB_REPOSITORY": "o/r",
    }
    done = subprocess.run(["bash", "-e", "-c", step["run"]], cwd=tmp_path, env=env, check=False)
    assert (done.returncode != 0) == (code != 0)


def test_each_capeval_part_uploads_only_the_results_it_wrote() -> None:
    path = ROOT / ".github" / "workflows" / "capeval-linux.yml"
    jobs = yaml.safe_load(path.read_text(encoding="utf-8"))["jobs"]
    parts = 0
    for name, job in jobs.items():
        steps = job["steps"]
        uploads = [n for n, s in enumerate(steps) if s.get("with", {}).get("path") == "benchmarks/results/capeval/"]
        if name == "verdict" or not uploads:
            continue
        parts += 1
        names = [s.get("name") for s in steps]
        checkout = next(n for n, s in enumerate(steps) if str(s.get("uses", "")).startswith("actions/checkout@"))
        assert names[checkout + 1] == "Mark the committed results"
        assert all(names[n - 1] == "Keep only the results this job wrote" for n in uploads)
    assert parts == 4


@pytest.mark.skipif(os.name == "nt", reason="the workflow steps run in bash on Linux runners")
def test_the_prune_step_drops_only_files_older_than_the_mark(tmp_path: Path) -> None:
    path = ROOT / ".github" / "workflows" / "capeval-linux.yml"
    steps = yaml.safe_load(path.read_text(encoding="utf-8"))["jobs"]["compare"]["steps"]
    run = {s.get("name"): s.get("run") for s in steps}
    mark, prune = run["Mark the committed results"], run["Keep only the results this job wrote"]
    results = tmp_path / "benchmarks" / "results" / "capeval"
    results.mkdir(parents=True)
    (results / "adapter-shard-lumen-head.json").write_text("{}", encoding="utf-8")
    (results / "reads.jsonl").write_text("old\n", encoding="utf-8")
    env = {**os.environ, "RUNNER_TEMP": str(tmp_path)}
    subprocess.run(["bash", "-c", f"sleep 0.05; {mark}; sleep 0.05"], cwd=tmp_path, env=env, check=True)
    (results / "reads.jsonl").write_text("old\nnew\n", encoding="utf-8")
    (results / "adapter-shard-hhem.json").write_text("{}", encoding="utf-8")
    subprocess.run(["bash", "-c", prune], cwd=tmp_path, env=env, check=True)
    assert sorted(f.name for f in results.iterdir()) == ["adapter-shard-hhem.json", "reads.jsonl"]


def workflow_step(job: str, name: str) -> dict[str, Any]:
    path = ROOT / ".github" / "workflows" / "capeval-linux.yml"
    steps = yaml.safe_load(path.read_text(encoding="utf-8"))["jobs"][job]["steps"]
    found: dict[str, Any] = next(s for s in steps if s.get("name") == name)
    return found


def test_the_verdict_step_clears_every_file_the_run_should_replace() -> None:
    rerun = workflow_step("verdict", "Render the verdict")["env"]["RERUN"]
    assert rerun == "${{ inputs.only == 'memory' && 'memory*.json' || '*.json' }}"


@pytest.mark.skipif(os.name == "nt", reason="the workflow steps run in bash on Linux runners")
@pytest.mark.parametrize(
    ("job", "name", "stop", "rerun", "gone"),
    [
        ("adapter-combine", "Combine the adapter shards", "uv run", "", {"adapter-shard-hhem.json"}),
        (
            "verdict",
            "Render the verdict",
            "uv sync",
            "*.json",
            {"adapter-shard-hhem.json", "drift.json", "memory.json"},
        ),
        ("verdict", "Render the verdict", "uv sync", "memory*.json", {"memory.json"}),
    ],
)
def test_a_part_that_wrote_nothing_does_not_fall_back_to_its_committed_result(
    tmp_path: Path, job: str, name: str, stop: str, rerun: str, gone: set[str]
) -> None:
    step = workflow_step(job, name)
    results = tmp_path / "benchmarks" / "results" / "capeval"
    results.mkdir(parents=True)
    old = {"adapter-shard-hhem.json", "drift.json", "memory.json"}
    kept = {"adapter-shard-hhem-first.json", "memory-first.json", "README.md"}
    for file in old | kept:
        (results / file).write_text("old", encoding="utf-8")
    (results / "reads.jsonl").write_text("a\n", encoding="utf-8")
    part = tmp_path / ("shards" if job == "adapter-combine" else "parts") / "capeval-adapter-shipped"
    part.mkdir(parents=True)
    (part / "adapter-shard-shipped.json").write_text("new", encoding="utf-8")
    (part / "reads.jsonl").write_text("a\nb\n", encoding="utf-8")
    cwd = tmp_path / step.get("working-directory", ".")
    cwd.mkdir(exist_ok=True)
    env = {**os.environ, "RUNNER_TEMP": str(tmp_path), "RERUN": rerun}
    subprocess.run(["bash", "-e", "-c", step["run"].split(stop)[0]], cwd=cwd, env=env, check=True)
    assert {f.name for f in results.iterdir()} == (old - gone) | kept | {"adapter-shard-shipped.json", "reads.jsonl"}
    assert (results / "adapter-shard-shipped.json").read_text(encoding="utf-8") == "new"
    if job == "verdict":
        assert (results / "reads.jsonl").read_text(encoding="utf-8") == "a\nb\n"


class Kills:
    def __init__(self) -> None:
        self.count = 0

    def add(self) -> None:
        self.count += 1


@pytest.fixture
def kills(monkeypatch: pytest.MonkeyPatch) -> Kills:
    found = Kills()
    monkeypatch.setattr(memcap, "oom_kills", lambda: found.count)
    return found


def finished(returncode: int, stderr: str = "", stdout: str = "") -> subprocess.CompletedProcess[str]:
    return subprocess.CompletedProcess([], returncode, stdout, stderr)


BROKEN_POOL = "concurrent.futures.process.BrokenProcessPool: A process in the process pool was terminated abruptly\n"


def test_the_kill_counter_reads_the_scope_and_never_guesses(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr(memcap, "scope", lambda: tmp_path)
    monkeypatch.setattr(sys, "platform", "linux")
    monkeypatch.delenv(memcap.CAPPED, raising=False)
    (tmp_path / "memory.events").write_text("low 0\nmax 9\noom 4\noom_kill 3\noom_group_kill 0\n", encoding="utf-8")
    assert memcap.oom_kills() == 3
    (tmp_path / "memory.events").unlink()
    assert memcap.oom_kills() is None
    assert memcap.Watch().kills() == 0
    monkeypatch.setenv(memcap.CAPPED, "1")
    with pytest.raises(RuntimeError, match="cannot count its OOM kills"):
        memcap.oom_kills()
    monkeypatch.setattr(memcap, "scope", lambda: None)
    with pytest.raises(RuntimeError, match="not in a systemd scope"):
        memcap.oom_kills()


def lumen_shard(
    monkeypatch: pytest.MonkeyPatch, out: Path, name: str, train: Any = None, bench: Any = None, rows: Any = None
) -> dict[str, Any]:
    inputs = SimpleNamespace(text={}, everything=[], train_rows=rows or (lambda cli: [{"label": 1.0}]))
    monkeypatch.setattr(h2h_adapter, "Inputs", lambda *args: inputs)
    monkeypatch.setattr(h2h_adapter, "blocked_reason", lambda smoke: None)
    monkeypatch.setattr(h2h_adapter, "cli_train", lambda args: train() if args[0] == "train" else finished(0))
    monkeypatch.setattr(h2h_adapter, "bench", lambda *args: bench())
    return h2h_adapter.shard(name, "lumen", out, False)


def combined_statuses(out: Path) -> list[str]:
    for name in ("lumen-head", "lumen-bitfit", "lumen-lora", "shipped"):
        if not h2h_adapter.shard_path(out, name).exists():
            shard_file(out, name, tried={"mode": name, "floor_sets_passed": True}, preds=[1])
    return [str(c["lumen"]["status"]) for c in h2h_adapter.combine_shards(out, False)["comparisons"]]


@pytest.mark.parametrize("name", h2h_adapter.LUMEN_SHARDS)
def test_a_killed_lumen_training_child_blocks_both_comparisons(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, kills: Kills, name: str
) -> None:
    def killed() -> subprocess.CompletedProcess[str]:
        kills.add()
        return finished(1, BROKEN_POOL)

    value = lumen_shard(monkeypatch, tmp_path, name, killed)

    assert value["status"] == "not run (budget)" and "preds" not in value and "tried" not in value
    assert combined_statuses(tmp_path) == ["not run (budget)"] * 2


@pytest.mark.parametrize("done", [finished(-9), finished(137), finished(1, "Traceback\nMemoryError\n")])
def test_lumen_training_out_of_memory_is_over_budget_without_the_counter(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, kills: Kills, done: subprocess.CompletedProcess[str]
) -> None:
    assert lumen_shard(monkeypatch, tmp_path, "lumen-head", lambda: done)["blocked"][0] == "budget"
    assert combined_statuses(tmp_path) == ["not run (budget)"] * 2


def test_an_ordinary_lumen_training_error_is_not_an_oom_kill(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, kills: Kills
) -> None:
    kills.add()
    for stderr in ("ValueError: bad row\n", BROKEN_POOL, ""):
        value = lumen_shard(monkeypatch, tmp_path, "lumen-head", lambda stderr=stderr: finished(1, stderr))
        assert value["status"] == "ok" and "blocked" not in value
        assert value["tried"] == {"mode": "head", "error": rivals.last_message(stderr)}


def test_a_kill_anywhere_in_a_lumen_shard_blocks_it(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, kills: Kills
) -> None:
    def killed_bench() -> list[int]:
        raise subprocess.CalledProcessError(-9, "lumen")

    def hidden_kill() -> list[int]:
        kills.add()
        return [1]

    def broken_bench() -> list[int]:
        raise subprocess.CalledProcessError(2, "lumen")

    for bench in (killed_bench, hidden_kill):
        value = lumen_shard(monkeypatch, tmp_path, "shipped", bench=bench)
        assert value["blocked"][0] == "budget" and "preds" not in value
        assert combined_statuses(tmp_path) == ["not run (budget)"] * 2
    with pytest.raises(subprocess.CalledProcessError):
        lumen_shard(monkeypatch, tmp_path, "shipped", bench=broken_bench)


def test_a_kill_before_a_rival_starts_stops_only_that_rival(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, kills: Kills
) -> None:
    def killed(cli: Any) -> list[dict[str, Any]]:
        raise memcap.OverBudget("lumen learn fit was killed")

    value = lumen_shard(monkeypatch, tmp_path, "setfit", rows=killed)
    assert value["status"] == "not run (budget)" and "blocked" not in value


def stub_rival(monkeypatch: pytest.MonkeyPatch, tmp_path: Path, body: str) -> rivals.Rival:
    script = tmp_path / "stub_worker.py"
    script.write_text(f"import json, os, sys\nfrom pathlib import Path\n{body}\n", encoding="utf-8")
    monkeypatch.setattr(rivals, "WORKER", script)
    monkeypatch.setenv("CAPEVAL_PY_CLASSIC", sys.executable)
    return rivals.Rival("classic")


def reason_of(call: Any) -> str:
    with pytest.raises(rivals.NotRun) as raised:
        call()
    return raised.value.reason


@pytest.mark.parametrize("task", ["labels_batch", "memory_batch"])
def test_a_rival_whose_pool_child_is_killed_is_over_budget(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, kills: Kills, task: str
) -> None:
    rival = stub_rival(monkeypatch, tmp_path, f"sys.exit({BROKEN_POOL!r})")
    assert reason_of(lambda: rival(task, {})) == "error"

    run = subprocess.run

    def killing(*args: Any, **kwargs: Any) -> Any:
        kills.add()
        return run(*args, **kwargs)

    monkeypatch.setattr(subprocess, "run", killing)
    assert reason_of(lambda: rival(task, {})) == "budget"
    hides = stub_rival(monkeypatch, tmp_path, "Path(sys.argv[3]).write_text('{}')")
    assert reason_of(lambda: hides(task, {})) == "budget"


ASK = "print(json.dumps({'knobs': {}}), flush=True)\n"
DIES = {
    "killed": (ASK + "sys.stdin.readline()\nsys.exit(137)", "budget"),
    "memory": (ASK + "sys.stdin.readline()\nraise MemoryError", "budget"),
    "error": (ASK + "sys.stdin.readline()\nraise ValueError('bad knob')", "error"),
    "silent": (ASK + "sys.stdin.readline()", "error"),
}


@pytest.mark.parametrize("how", sorted(DIES))
def test_a_dead_optimiser_keeps_its_reason(monkeypatch: pytest.MonkeyPatch, tmp_path: Path, how: str) -> None:
    body, reason = DIES[how]
    rival = stub_rival(monkeypatch, tmp_path, body)
    assert reason_of(lambda: rival.optimise({}, lambda knobs: 1.0)) == reason


def test_a_finished_optimiser_returns_its_best(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    body = ASK + "value = json.loads(sys.stdin.readline())\nPath(sys.argv[3]).write_text(json.dumps(value))"
    assert stub_rival(monkeypatch, tmp_path, body).optimise({}, lambda knobs: 2.5) == {"value": 2.5}


def test_an_optimiser_that_does_not_exit_is_stopped(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr(rivals, "EXIT_SECONDS", 0.5)
    monkeypatch.setattr(rivals, "converse", lambda *args: None)
    rival = stub_rival(monkeypatch, tmp_path, "import time\ntime.sleep(30)")
    assert reason_of(lambda: rival.optimise({}, lambda knobs: 1.0)) == "budget"


def recipe_stubs(monkeypatch: pytest.MonkeyPatch, mean: Any) -> None:
    names = [SimpleNamespace(name=n) for n in ("a", "b")]
    monkeypatch.setattr(compare, "pool", lambda smoke: {})
    monkeypatch.setattr(h2h_recipe, "split", lambda pool, seed: names)
    monkeypatch.setattr(h2h_recipe, "Fitness", lambda *args: SimpleNamespace(mean=mean))
    monkeypatch.setattr(h2h_recipe, "search", lambda *args: {"evaluated": 1, "winner": None})
    monkeypatch.setattr(h2h_recipe, "held_labels", lambda *args: 5.0)


def test_a_rival_killed_before_its_reply_is_written_keeps_the_recipe_file(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    started: list[Any] = []
    popen = subprocess.Popen

    def record(*args: Any, **kwargs: Any) -> Any:
        started.append(popen(*args, **kwargs))
        return started[-1]

    def mean(*args: Any) -> tuple[float]:
        started[-1].wait(timeout=30)
        return (1.0,)

    recipe_stubs(monkeypatch, mean)
    stub_rival(monkeypatch, tmp_path, ASK + "os._exit(137)")
    monkeypatch.setattr(subprocess, "Popen", record)

    h2h_recipe.run("lumen", tmp_path, True)

    found = common.read_json(tmp_path / "recipe.json")["comparisons"][0]
    assert sum("optimise" in process.args for process in started) == 4
    assert [r["status"] for r in found["rivals"]] == ["not run (budget)"] * 2
    assert found["lumen"]["value"] == 5.0


def test_a_killed_recipe_fold_is_over_budget_and_a_crashed_one_is_not(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, kills: Kills
) -> None:
    class Pool:
        dies_of_memory = True

        def __init__(self, workers: int) -> None:
            pass

        def __enter__(self) -> "Pool":
            return self

        def __exit__(self, *args: object) -> None:
            pass

        def map(self, *args: Any) -> Any:
            if Pool.dies_of_memory:
                kills.add()
            raise BrokenProcessPool("terminated abruptly")

    recipe_stubs(monkeypatch, None)
    monkeypatch.setattr(h2h_recipe, "ProcessPoolExecutor", Pool)
    with pytest.raises(memcap.OverBudget):
        h2h_recipe.run("lumen", tmp_path, False)
    Pool.dies_of_memory = False
    with pytest.raises(BrokenProcessPool):
        h2h_recipe.run("lumen", tmp_path, False)


def test_a_killed_venn_abers_probe_is_over_budget_not_missing(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    claims = [Claim("a", i, i % 2, i % 2, 0.5, 1) for i in range(40)]
    monkeypatch.setattr(compare, "pool", lambda smoke: {})
    monkeypatch.setattr(
        h2h_l1, "split", lambda pool, seed: [SimpleNamespace(name="a", eval=claims, holdout=claims, stream=claims)]
    )
    monkeypatch.setattr(h2h_l1, "platt", lambda champion, score: score)

    def history(collections: Any, seed: int, cli_: Any) -> Any:
        return [[{"count": 0, "eval": [c.pred for c in col.eval], "rows": [], "champion": None}] for col in collections]

    monkeypatch.setattr(h2h_l1, "history", history)
    monkeypatch.setattr(h2h_l1, "cuts_of", lambda found, scores: {})

    def statuses(probe: Any) -> dict[str, str]:
        calls: list[int] = []

        def rival(task: str, request: dict[str, Any]) -> Any:
            calls.append(1)
            return {"results": [{}]} if len(calls) == 1 else probe()

        stand_in: Any = rival
        found = h2h_l1.run("lumen", tmp_path, True, stand_in)["comparisons"][0]["rivals"]
        return {r["name"]: r["status"] for r in found}

    def killed() -> Any:
        raise rivals.killed("calibrators")

    venn = [a for a in h2h_l1.ARMS if a.startswith("venn_abers")]
    assert {statuses(killed)[a] for a in venn} == {"not run (budget)"}
    assert {statuses(lambda: {"results": [{"probabilities": {}}]})[a] for a in venn} == {"not run (install)"}
    assert {statuses(lambda: {"results": [{"probabilities": {"venn_abers": []}}]})[a] for a in venn} == {"ok"}


def test_a_killed_self_check_names_its_reason() -> None:
    def rival(task: str, request: dict[str, Any]) -> Any:
        raise rivals.killed(task)

    assert h2h_memory.serves_nothing_new(rival) == "not run (budget)"


def test_a_killed_lumen_command_is_over_budget_and_a_failed_one_is_not(monkeypatch: pytest.MonkeyPatch) -> None:
    codes = [-9, 137, 1]
    monkeypatch.setattr(subprocess, "run", lambda *args, **kwargs: finished(codes[0]))
    lumen = LumenCli("lumen")
    running = server.Server("lumen", Path("."), "http://127.0.0.1:1", {})
    context = conformance.Context("lumen", Path("."), True, (0,))
    calls: list[tuple[Any, type[Exception]]] = [
        (lambda: lumen.fit({}), RuntimeError),
        (lambda: lumen.estimate([]), RuntimeError),
        (lambda: running.cli("ingest"), AssertionError),
        (lambda: conformance.lumen_json(context, ["learn", "cap"], {}), RuntimeError),
    ]
    while codes:
        for call, ordinary in calls:
            with pytest.raises(ordinary if codes[0] == 1 else memcap.OverBudget) as raised:
                call()
            assert isinstance(raised.value, memcap.OverBudget) == (codes[0] != 1)
        codes.pop(0)


def test_a_killed_lumen_server_is_over_budget(monkeypatch: pytest.MonkeyPatch, kills: Kills) -> None:
    class Process:
        returncode: int | None = None

        def __init__(self, *args: Any, **kwargs: Any) -> None:
            pass

        def poll(self) -> int | None:
            return Process.returncode

        def terminate(self) -> None:
            pass

        def wait(self, timeout: float) -> int:
            return 0

    monkeypatch.setattr(subprocess, "Popen", Process)
    monkeypatch.setattr(server, "wait", lambda *args: None)

    def use(body: Any) -> None:
        with server.lumen_server("lumen", ingest=False):
            body()

    def fails() -> None:
        raise ValueError("connection reset")

    def fails_after_a_kill() -> None:
        kills.add()
        fails()

    use(lambda: None)
    with pytest.raises(ValueError):
        use(fails)
    for body in (fails_after_a_kill, kills.add):
        with pytest.raises(memcap.OverBudget):
            use(body)
    Process.returncode = -9
    for body in (fails, lambda: None):
        with pytest.raises(memcap.OverBudget):
            use(body)


def test_a_killed_text_reader_is_over_budget(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr(devtext, "record", lambda out, purpose: None)

    def reading(reason: str) -> None:
        def rival(task: str, request: dict[str, Any]) -> Any:
            raise rivals.NotRun(reason, "detail")

        stand_in: Any = rival
        devtext.load({}, tmp_path, False, "test", stand_in)

    with pytest.raises(memcap.OverBudget):
        reading("budget")
    with pytest.raises(rivals.NotRun):
        reading("error")


def test_every_comparison_of_a_killed_job_is_not_run_for_budget(tmp_path: Path) -> None:
    def killed(binary: str, out: Path, smoke: bool) -> dict[str, Any]:
        raise memcap.OverBudget("lumen learn fit was killed")

    seen: list[str] = []
    for job in cli.COMPARISONS:
        for _, name, identifiers in cli.modules(job):
            cli.within_budget(killed, name, identifiers, "lumen", tmp_path, False)
            found = common.read_json(tmp_path / f"{name}.json")["comparisons"]
            assert [c["lumen"]["status"] for c in found] == ["not run (budget)"] * len(identifiers)
            seen += identifiers
    assert sorted(seen) == sorted(verdict.ORDER)
    assert {row["reason"] for row in verdict.judge(verdict.load(tmp_path)).values()} == {"not run (budget)"}


def test_a_checker_killed_in_the_trigger_scan_is_over_budget(monkeypatch: pytest.MonkeyPatch, kills: Kills) -> None:
    context = conformance.Context("lumen", Path("."), True, (0,))

    def status(code: int) -> str:
        def bench(*args: Any) -> Any:
            raise subprocess.CalledProcessError(code, "lumen")

        monkeypatch.setattr(gate, "bench", bench)
        return conformance.attempt(conformance.trigger_scan(), context).status

    assert status(-9) == conformance.OVER_BUDGET
    assert status(1) == conformance.NOT_CHECKABLE

    def scan(*args: Any) -> Any:
        raise subprocess.CalledProcessError(-9, "lumen")

    monkeypatch.setattr(gate, "bench", lambda *args: [])
    monkeypatch.setattr(gate, "scan_triggers", scan)
    assert conformance.attempt(conformance.trigger_scan(), context).status == conformance.OVER_BUDGET


def test_a_step_with_a_killed_child_is_over_budget_whatever_it_reports(tmp_path: Path, kills: Kills) -> None:
    context = conformance.Context("lumen", tmp_path, True, (0,))

    def step(status: str, killed: bool) -> conformance.Outcome:
        def run(context: conformance.Context) -> conformance.Outcome:
            if killed:
                kills.add()
            if status == "raises":
                raise ValueError("connection reset")
            return conformance.Outcome(status, "seen")

        return conformance.attempt(conformance.Step("s", run), context)

    for status in (conformance.PASS, conformance.NOT_CHECKABLE):
        assert step(status, False) == conformance.Outcome(status, "seen")
        outcome = step(status, True)
        assert outcome.status == conformance.OVER_BUDGET
        assert f"it reported {status}: seen" in outcome.detail and outcome.finding
    assert step("raises", True).status == conformance.OVER_BUDGET
    with pytest.raises(ValueError):
        step("raises", False)


def test_a_reported_fail_stays_a_fail_when_a_process_is_killed(tmp_path: Path, kills: Kills) -> None:
    context = conformance.Context("lumen", tmp_path, True, (0,))

    def step(detail: str) -> conformance.Outcome:
        def run(context: conformance.Context) -> conformance.Outcome:
            kills.add()
            return conformance.Outcome(conformance.FAIL, detail, "the champion changed 7 G1 verdicts")

        return conformance.attempt(conformance.Step("s", run), context)

    failed = step("the champion changed 7 G1 verdicts")
    assert failed.status == conformance.FAIL and failed.finding == "the champion changed 7 G1 verdicts"
    assert "killed at the memory cap" in failed.detail
    assert conformance.combine([failed, conformance.Outcome(conformance.PASS, "")]) == conformance.FAIL
    assert step("process didn't exit successfully: x (signal: 9, SIGKILL: kill)").status == conformance.FAIL


def test_a_killed_compiler_or_test_binary_is_over_budget_in_cargo_only(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    context = conformance.Context("lumen", tmp_path, True, (0,))
    line = "error: test failed, process didn't exit successfully: `target/x` (signal: 9, SIGKILL: kill)\n"
    monkeypatch.setattr(subprocess, "run", lambda *a, **k: finished(101, line))
    killed = conformance.cargo("lumen-store", "t").run(context)
    assert killed.status == conformance.OVER_BUDGET
    assert killed.finding.startswith("cargo test -p lumen-store t: not run (budget): lumen-store t: the compiler")
    assert "signal: 9" in killed.finding
    monkeypatch.setattr(subprocess, "run", lambda *a, **k: finished(101, "test t ... FAILED\n"))
    assert conformance.cargo("lumen-store", "t").run(context).status == conformance.FAIL


def test_a_training_kill_in_any_shard_fails_the_peak_rule(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr(conformance, "ROOT", tmp_path)
    monkeypatch.setattr(common, "ROOT", tmp_path)
    out = tmp_path / common.RESULTS
    shard_file(out, "lumen-head", blocked=["budget", "killed in scoring"])
    shard_file(out, "lumen-lora", blocked=["budget", "lora training killed", "training"])
    assert combined_statuses(out) == ["not run (budget)"] * 2
    context = conformance.Context("lumen", tmp_path, True, (0,))
    assert conformance.quantised_export().run(context).status == conformance.FAIL


def test_a_killed_lumen_training_fails_the_training_peak_rule(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, kills: Kills
) -> None:
    monkeypatch.setattr(conformance, "ROOT", tmp_path)
    monkeypatch.setattr(common, "ROOT", tmp_path)
    context = conformance.Context("lumen", tmp_path, True, (0,))
    out = tmp_path / common.RESULTS

    def killed() -> subprocess.CompletedProcess[str]:
        kills.add()
        return finished(-9)

    lumen_shard(monkeypatch, out, "lumen-head", killed)
    assert combined_statuses(out) == ["not run (budget)"] * 2
    assert conformance.quantised_export().run(context).status == conformance.FAIL

    (out / "adapter-shard-lumen-head.json").unlink()
    shard_file(out, "lumen-head", blocked=["budget", "a process of the lumen-head shard was killed"])
    assert combined_statuses(out) == ["not run (budget)"] * 2
    assert conformance.quantised_export().run(context).status == conformance.OVER_BUDGET


def test_the_verdict_explains_a_killed_lumen_comparison(tmp_path: Path) -> None:
    def killed(binary: str, out: Path, smoke: bool) -> dict[str, Any]:
        raise memcap.OverBudget("lumen learn fit was killed: it fails the laptop limit")

    for job in cli.COMPARISONS:
        for _, name, identifiers in cli.modules(job):
            cli.within_budget(killed, name, identifiers, "lumen", tmp_path, False)
    text = verdict.run(tmp_path).read_text(encoding="utf-8")
    assert "- H-G Lumen: not run (budget): lumen learn fit was killed: it fails the laptop limit" in text
    assert "Rivals not run" not in text


@pytest.mark.parametrize("returncode", [1, 101])
def test_a_lumen_command_that_runs_out_of_memory_is_over_budget(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, returncode: int
) -> None:
    context = conformance.Context("lumen", tmp_path, True, (0,))
    monkeypatch.setattr(subprocess, "run", lambda *a, **k: finished(returncode, "std::bad_alloc: out of memory\n"))
    with pytest.raises(memcap.OverBudget):
        conformance.lumen_json(context, ["learn", "fit"], {})
    with pytest.raises(memcap.OverBudget):
        LumenCli("lumen").run(["learn", "fit"], "")
    with pytest.raises(memcap.OverBudget):
        LumenCli("lumen").estimate([{"text": "a"}], 1)
    monkeypatch.setattr(h2h_adapter, "cli_train", lambda args: finished(returncode, "std::bad_alloc\n"))
    with pytest.raises(memcap.OverBudget):
        h2h_adapter.fetch_base(tmp_path)
    with pytest.raises(memcap.OverBudget):
        server.Server("lumen", tmp_path, "http://x", {}).cli("status")
    monkeypatch.setattr(subprocess, "run", lambda *a, **k: finished(returncode, "no such file\n"))
    with pytest.raises(RuntimeError) as error:
        conformance.lumen_json(context, ["learn", "fit"], {})
    assert not isinstance(error.value, memcap.OverBudget)


def test_a_blocked_comparison_keeps_its_timing_and_stops_its_heartbeat(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    monkeypatch.setenv(common.HEARTBEAT, "0.05")
    started: list[common.Provenance] = []

    def killed(binary: str, out: Path, smoke: bool) -> dict[str, Any]:
        provenance = common.Provenance("labels", (), smoke)
        started.append(provenance)
        provenance.stage("seeds", 3)
        time.sleep(0.2)
        raise memcap.OverBudget("lumen learn fit was killed")

    cli.within_budget(killed, "labels", ("H-B",), "lumen", tmp_path, False)
    written = common.read_json(tmp_path / "labels.json")["provenance"]
    assert started[0].progress.stopped.is_set()
    assert "seeds" in written["stage_seconds"] and written["wall_seconds"] >= 0.2


def test_an_over_budget_check_is_never_a_pass() -> None:
    passed, over = conformance.Outcome(conformance.PASS, ""), conformance.Outcome(conformance.OVER_BUDGET, "")
    assert conformance.combine([passed, over]) == conformance.OVER_BUDGET
    assert conformance.combine([over, conformance.Outcome(conformance.FAIL, "")]) == conformance.FAIL
    assert verdict.capability_word([conformance.PASS, conformance.OVER_BUDGET], []) == verdict.NOT_MEASURABLE


def test_a_live_step_passes_an_over_budget_error_on(tmp_path: Path) -> None:
    def procedure(binary: str, work: Path) -> str:
        raise memcap.OverBudget("the Lumen server was killed")

    context = conformance.Context("lumen", tmp_path, True, (0,))
    assert conformance.attempt(conformance.live("s", procedure), context).status == conformance.OVER_BUDGET


def test_the_export_check_names_a_killed_adapter_job(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr(conformance, "ROOT", tmp_path)
    monkeypatch.setattr(common, "ROOT", tmp_path)
    context = conformance.Context("lumen", tmp_path, True, (0,))
    assert conformance.quantised_export().run(context).status == conformance.NOT_CHECKABLE
    out = tmp_path / common.RESULTS
    for reason, status in (("budget", conformance.OVER_BUDGET), ("install", conformance.NOT_CHECKABLE)):
        compare.write(out, "adapter", [compare.blocked("H-G", reason, "why")], common.Provenance("adapter"))
        assert conformance.quantised_export().run(context).status == status


def test_the_verdict_skips_the_kept_first_files(tmp_path: Path) -> None:
    def part(name: str, commit: str, check: str) -> None:
        provenance = {"commit": commit, "run_id": commit, "smoke": False}
        value = {"checks": {check: {"status": "pass"}}, "guarded_hashes_unchanged": True, "provenance": provenance}
        common.write_json(tmp_path / f"{name}.json", value)

    part("conformance", "new", "C1")
    part("conformance-first", "old", "C2")
    assert list(verdict.checks(tmp_path)[0]) == ["C1"]
    assert "Commit: new   " in verdict.run(tmp_path).read_text(encoding="utf-8")


def test_the_probe_pattern_needs_a_kernel_kill_line() -> None:
    workflow = (ROOT / ".github" / "workflows" / "capeval-linux.yml").read_text(encoding="utf-8")
    pattern = re.search(r"OOM_LINE: '(.+)'", workflow)
    assert pattern is not None
    started = "[capped] Started capeval-1-2.scope - /usr/bin/bash -c ... python3 benchmarks/capeval/oom_probe.py."
    killed = "[capped] kernel: Memory cgroup out of memory: Killed process 3021 (python3) total-vm:7358140kB"
    assert re.search(pattern[1], killed)
    assert not re.search(pattern[1], started)


def test_a_killed_base_download_is_over_budget_and_a_failed_one_is_an_error(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, kills: Kills
) -> None:
    inputs = SimpleNamespace(text={}, everything=[], train_rows=lambda cli: [])
    monkeypatch.setattr(h2h_adapter, "Inputs", lambda *args: inputs)
    for code, status in ((-9, "not run (budget)"), (1, "not run (error)")):
        done = finished(code, "OSError: no network")
        monkeypatch.setattr(h2h_adapter, "cli_train", lambda args, done=done: done)
        value = h2h_adapter.shard("setfit", "lumen", tmp_path, False)
        assert value["status"] == status and "blocked" not in value


def test_a_second_blocked_comparison_does_not_borrow_the_first_ones_provenance(tmp_path: Path) -> None:
    def first(binary: str, out: Path, smoke: bool) -> dict[str, Any]:
        provenance = common.Provenance("calibration", (), smoke)
        provenance.stage("seeds")
        raise memcap.OverBudget("killed")

    def second(binary: str, out: Path, smoke: bool) -> dict[str, Any]:
        raise memcap.OverBudget("killed")

    cli.within_budget(first, "calibration", ("H-C",), "lumen", tmp_path, False)
    cli.within_budget(second, "drift", ("H-D",), "lumen", tmp_path, False)
    written = common.read_json(tmp_path / "drift.json")["provenance"]
    assert written["job"] == "drift" and "seeds" not in written["stage_seconds"]

import json
import math
import os
import random
import statistics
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
    h2h_memory,
    h2h_redaction,
    h2h_rerank,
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
    whole = {name: [{}] * n for name, n in h2h_adapter.FLOOR_ROWS.items()}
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


def test_the_trigger_check_fails_a_champion_that_moves(monkeypatch: pytest.MonkeyPatch) -> None:
    from lumen_lab.adapter import gate

    context = conformance.Context("lumen", Path("."), True, (0,))
    monkeypatch.setattr(gate, "bench", lambda *args: [])
    monkeypatch.setattr(gate, "scan_triggers", lambda *args: {"tokens": {}, "flips": {gate.CHAMPION: 0}})
    assert conformance.trigger_scan().run(context).status == conformance.PASS
    monkeypatch.setattr(gate, "scan_triggers", lambda *args: {"tokens": {}, "flips": {gate.CHAMPION: 2}})
    assert conformance.trigger_scan().run(context).status == conformance.FAIL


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

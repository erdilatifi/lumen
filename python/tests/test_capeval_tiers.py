import argparse
import importlib.util
import json
import math
import re
import subprocess
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest

from lumen_lab.adapter import tiercli
from lumen_lab.capeval import cli, common, conformance, devtext, h2h_adapter, h2h_tiers, tier_arms, tiers, verdict
from lumen_lab.learnsim import s7
from lumen_lab.learnsim.data import Claim, Collection
from lumen_lab.paths import ROOT

SEEDS = [0, 1, 2, 3, 4]
LABELS = "1100110011"


def flipped(text: str, wrong: int) -> str:
    return "".join(str(1 - int(c)) if i < wrong else c for i, c in enumerate(text))


def samplers(reach: int) -> dict[str, Any]:
    def runs(at: int) -> list[dict[str, Any]]:
        curve = {p: [81.0 if int(p) >= at else 70.0] for p in ("100", "250", "500", "1000", "2000")}
        return [{"seed": s, "labels": 3000, "curve": curve, "target_parts": [80.0]} for s in SEEDS]

    return {"random": runs(2000), "active+audit": runs(reach)}


def record(tier: str, wrong: int, reach: int = 500) -> dict[str, Any]:
    preds = {arm: flipped(LABELS, 3) for arm in tiers.ARMS} | {"l1+l3": flipped(LABELS, wrong)}
    return {
        "tier": tier,
        "seeds": SEEDS,
        "split_sha256": "split",
        "data_sha256": "data",
        "fingerprint": {str(s): "f" for s in SEEDS},
        "cells": [
            {"seed": s, "collection": name, "index": list(range(len(LABELS))), "labels": LABELS, "preds": preds}
            for s in SEEDS
            for name in ("a", "b")
        ],
        "h3": {"samplers": samplers(reach), "audit_coverage": 0.96},
    }


def probe(narrow: list[int], wide: list[int]) -> dict[str, Any]:
    def base(flips: list[int]) -> dict[str, Any]:
        found = {f"c{i}": n for i, n in enumerate(flips)}
        return {"flips_by_claim": found, "flips_first3_by_claim": found}

    return {
        "seed": 1,
        "tokens": list(range(4)),
        "data_sha256": "data",
        "bases": {"xsmall": base(narrow), "base": base(wide)},
    }


def test_compare_tiers_refuses_mismatched_splits() -> None:
    for key, value in (("split_sha256", "other"), ("data_sha256", None), ("seeds", [0])):
        with pytest.raises(tiers.Refused, match=key):
            tiers.compare_tiers(record("lite", 2), record("workstation", 1) | {key: value}, "HT1")
    moved = record("workstation", 1)
    moved["cells"][0] = moved["cells"][0] | {"labels": flipped(LABELS, 1)}
    with pytest.raises(tiers.Refused, match="eval claims"):
        tiers.compare_tiers(record("lite", 2), moved, "HT1")
    with pytest.raises(tiers.Refused, match="HT9"):
        tiers.compare_tiers(record("lite", 2), record("workstation", 1), "HT9")


def test_compare_tiers_family_level() -> None:
    assert round(tiers.ALPHA, 4) == 0.0167
    found = tiers.compare_tiers(record("lite", 2), record("workstation", 1), "HT1")
    assert found["alpha"] == tiers.ALPHA and found["draws"] == 1000 and found["pairs"] == 10
    assert found["passes"] and found["point"] > 1 and found["interval"][0] > 0
    assert round(tiers.compare_tiers(record("lite", 2), record("workstation", 1), "HT3")["percentile"], 2) == 98.33


def test_ht2_reports_a_drop_and_the_skipped_tiers() -> None:
    found = tiers.ht2([record("workstation", 3), record("lite", 1)])
    assert not found["passes"] and found["drops"][0][:2] == ["lite", "workstation"]
    assert found["skipped"] == ["standard", "server"]


def test_ht3_infinite_rule() -> None:
    assert tiers.label_ratio(math.inf, math.inf) == math.inf
    assert tiers.label_ratio(500, math.inf) == math.inf
    assert tiers.label_ratio(math.inf, 500) == 0.0
    found = tiers.ht3(record("lite", 2, reach=10_000), record("workstation", 1, reach=10_000))
    assert found["ratio"] == "never" and not found["passes"]
    assert found["labels_to_target"] == {"lite": "never", "workstation": "never"}


def test_ht3_seed_bootstrap() -> None:
    assert tiers.upper_percentile([0.0] * 983 + [math.inf] * 17, 1 - tiers.ALPHA) == math.inf
    assert tiers.upper_percentile([0.0] * 984 + [math.inf] * 16, 1 - tiers.ALPHA) == 0.0
    found = tiers.ht3(record("lite", 2, reach=500), record("workstation", 1, reach=100))
    assert found["ratio"] == 0.2 and found["ratio_upper"] == 0.2 and found["passes"]
    assert found["samplers"]["workstation"]["passes"]


def test_ht4_sign_test() -> None:
    for positive, total, p in ((3, 4, 5 / 16), (6, 6, 1 / 64), (5, 6, 7 / 64), (0, 0, 1.0)):
        assert tiers.sign_test(positive, total) == p
    mixed = probe([3, 2, 2, 1, 0], [0, 0, 1, 1, 1])
    found = tiers.compare_tiers(tiers.probe_record(mixed, "xsmall"), tiers.probe_record(mixed, "base"), "HT4")
    assert (found["positive"], found["nonzero"], found["p"], found["passes"]) == (3, 4, 0.3125, False)
    clear = probe([2] * 6, [0] * 6)
    found = tiers.compare_tiers(tiers.probe_record(clear, "xsmall"), tiers.probe_record(clear, "base"), "HT4")
    assert found["p"] == 1 / 64 and found["passes"] and found["wide"]["all"]["pairs"] == 24


def test_the_report_judges_what_ran_and_names_the_rest(tmp_path: Path) -> None:
    for name, value in (("tier-lite", record("lite", 2)), ("tier-workstation", record("workstation", 1, reach=100))):
        common.write_json(tmp_path / f"{name}.json", value)
    common.write_json(tmp_path / "tier-workstation-repeat.json", record("workstation", 1, reach=100))
    value = h2h_tiers.run(tmp_path, ("workstation", "lite", "server"))
    rows = value["hypotheses"]
    assert rows["HT1"]["status"] == rows["HT2"]["status"] == rows["HT3"]["status"] == "pass"
    assert rows["HT4"]["status"] == rows["HT5b"]["status"] == "not measured"
    assert value["skipped"] == ["server"] and value["reproduced"]["workstation"]["within"]
    text = "\n".join(h2h_tiers.table(value))
    assert "| HT1 | pass |" in text and "Not run: server." in text
    common.write_json(tmp_path / "tier-workstation.json", record("workstation", 1) | {"data_sha256": "moved"})
    assert h2h_tiers.run(tmp_path, ("lite", "workstation"))["hypotheses"]["HT1"]["status"] == "void"


def test_lite_default_in_capeval(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    parser = argparse.ArgumentParser()
    cli.register(parser.add_subparsers())
    args = parser.parse_args(["capeval", "adapter"])
    assert args.tier == "lite" and args.tiers is None
    assert "tiers" not in cli.COMPARISONS
    assert not set(conformance.TIER_CHECKS) & set(conformance.CHECKS)
    assert common.tier_fields("lite") == {} and common.tier_of({}) == "lite"

    seen: list[list[str]] = []

    def train(given: list[str]) -> subprocess.CompletedProcess[str]:
        seen.append(given)
        return subprocess.CompletedProcess(given, 1, "", "refused")

    monkeypatch.setattr(h2h_adapter, "cli_train", train)
    for name in ("CAPEVAL_REHEARSAL_PACK", "CAPEVAL_FISHER"):
        monkeypatch.delenv(name, raising=False)
    h2h_adapter.learned_mode("lumen", tmp_path / "base", tmp_path, [], False, "head")
    h2h_adapter.learned_mode("lumen", tmp_path / "base", tmp_path, [], False, "head", "workstation")
    assert seen[0][:5] == ["train", "--base", str(tmp_path / "base"), "--data", str(tmp_path / "trusted.jsonl")]
    assert "--tier" not in seen[0]
    assert seen[1][:3] == ["train", "--tier", "workstation"] and "--base" not in seen[1]


def test_an_adapter_shard_names_a_tier_only_when_one_is_selected(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    monkeypatch.setattr(h2h_adapter, "blocked_reason", lambda smoke: None)
    monkeypatch.setattr(h2h_adapter, "fill_shard", lambda *a, **k: None)
    rival: Any = {}
    default = h2h_adapter.shard("shipped", "lumen", tmp_path, False, rival)
    lite = h2h_adapter.shard("shipped", "lumen", tmp_path, False, rival, "lite")
    wide = h2h_adapter.shard("shipped", "lumen", tmp_path, False, rival, "workstation")
    assert set(default) == set(lite) and "tier" not in default
    assert set(wide) - set(default) == {"tier"} and wide["tier"] == "workstation"
    with pytest.raises(RuntimeError, match="tier workstation"):
        h2h_adapter.combine_shards(tmp_path, False)


def test_the_hardware_tier_rows_leave_the_verdict_unchanged(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    efficacy = common.read_json(ROOT / verdict.EFFICACY)
    assert {f"HT{n}" for n in range(8)} <= set(efficacy)
    assert all(efficacy[f"HT{n}"]["status"] == "not measured" for n in range(8))
    before = {name: row for name, row in efficacy.items() if not name.startswith("HT")}
    assert verdict.headline([], efficacy, {}) == verdict.headline([], before, {})
    committed = ROOT / "benchmarks/results/capeval"
    now = verdict.render(committed)
    with monkeypatch.context() as patch:
        real = common.read_json
        patch.setattr(common, "read_json", lambda path: before if Path(path).name == "efficacy.json" else real(path))
        assert verdict.render(committed) == now
    empty = verdict.render(tmp_path)
    assert "## Hardware tiers" not in empty
    for tier, wrong in (("lite", 2), ("workstation", 1)):
        common.write_json(tmp_path / f"tier-{tier}.json", record(tier, wrong))
    h2h_tiers.run(tmp_path, ("lite", "workstation"))
    assert "## Hardware tiers" in verdict.render(tmp_path)


def test_tier_cells_score_as_the_s7_arms(monkeypatch: pytest.MonkeyPatch) -> None:
    def claim(index: int, label: int, pred: int) -> Claim:
        return Claim("s", index, label, pred, 0.9 if pred else 0.1, index)

    rows = [claim(i, i % 2, int(i % 3 == 0)) for i in range(12)]
    collections = [Collection("a", [], [], rows[:6]), Collection("b", [], [], rows[6:])]
    scores = {(c.subset, c.index): 0.8 if c.index % 4 < 2 else 0.2 for c in rows}
    trace: Any = SimpleNamespace()

    def l1(cli: Any, found: Any, cols: Any, given: Any) -> list[list[int]]:
        return [[c.pred if given is None else int(given[(c.subset, c.index)] >= 0.5) for c in col.eval] for col in cols]

    monkeypatch.setattr(s7, "base_scores", lambda *a: {k: 1 - v for k, v in scores.items()})
    monkeypatch.setattr(s7, "released", lambda found: [])
    monkeypatch.setattr(s7, "choose", lambda *a: None)
    monkeypatch.setattr(s7, "trained_scores", lambda *a: scores)
    monkeypatch.setattr(s7, "l1_verdicts", l1)
    monkeypatch.setattr(tier_arms, "simulate", lambda *a: trace)
    learner: Any = object()
    cli_: Any = object()
    base = s7.base_scores(learner, rows, {})
    expected = s7.arms_of(cli_, learner, trace, collections, {}, base, 3)
    texts: Any = {(c.subset, c.index): ("sentinel document", "sentinel claim") for c in rows}
    cells = tier_arms.cells_of(cli_, learner, texts, collections, 3)
    assert "sentinel" not in json.dumps(cells)
    assert [c["seed"] for c in cells] == [3, 3]
    for arm in tiers.ARMS:
        found = s7.evaluate(collections, [tiers.bits(c["preds"][arm]) for c in cells])
        assert found == expected[arm], arm


def test_gate_sources_name_no_tier(tmp_path: Path) -> None:
    paths = [ROOT / p for p in conformance.GATE_SOURCES]
    assert conformance.tier_uses(paths) == []
    named = tmp_path / "gate.rs"
    named.write_text("fn decide(tier: Tier) {}\n", encoding="utf-8")
    assert conformance.tier_uses([named]) == ["gate.rs:1"]


def test_the_kaggle_kernel_is_private_and_holds_no_token(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    spec = importlib.util.spec_from_file_location("tiers_kaggle", ROOT / "benchmarks/tiers/kaggle.py")
    assert spec and spec.loader
    kaggle = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(kaggle)
    monkeypatch.setenv("HF_TOKEN", "hf_sentinel_value")
    args = ["--user", "u", "--slug", "s", "--commit", "a" * 40, "--tier", "workstation", "--out", str(tmp_path)]
    args += ["--rehearsal", "u/r"]
    kaggle.main(args)
    source = (tmp_path / "kernel.py").read_text(encoding="utf-8")
    compile(source, "kernel.py", "exec")
    assert json.loads((tmp_path / "kernel-metadata.json").read_text(encoding="utf-8"))["is_private"] is True
    assert all("hf_sentinel_value" not in p.read_text(encoding="utf-8") for p in tmp_path.iterdir())
    printed = capsys.readouterr()
    assert "hf_sentinel_value" not in printed.out + printed.err
    assert "UserSecretsClient" in source and "print(" not in source
    with pytest.raises(SystemExit):
        kaggle.kernel("main", "workstation")


def test_secrets_are_given_only_to_dispatched_tier_jobs() -> None:
    text = (ROOT / ".github/workflows/tiers-linux.yml").read_text(encoding="utf-8")
    jobs = dict(zip(*[iter(re.split(r"^  ([a-z0-9-]+):$", text, flags=re.M)[1:])] * 2, strict=True))
    for name, body in jobs.items():
        if "secrets." in body:
            assert "if: github.event_name == 'workflow_dispatch'" in body, name


def test_each_tier_record_logs_its_dev_read(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    ledger = tmp_path / "ledger.jsonl"
    monkeypatch.setattr(devtext, "LEDGER", ledger)
    monkeypatch.setattr(tier_arms, "arms", lambda *a: {"kind": "tier-arm"})
    held = {"memory_max_bytes": 1, "cpus": 4}
    monkeypatch.setattr(tier_arms, "enforced", lambda tier, accel: held)
    args = argparse.Namespace(
        kind="arms", tier="lite", accel="none", seeds=[0], base="b", shards="s", lumen="l", pack=None, fisher=None
    )
    args.out = str(tmp_path / "out")
    tiercli.cmd_record(args)
    for path in (ledger, tmp_path / "out" / "reads.jsonl"):
        assert json.loads(path.read_text(encoding="utf-8"))["tier"] == "dev"
    assert common.read_json(tmp_path / "out" / "tier-lite.json") == {"kind": "tier-arm", "envelope": held}

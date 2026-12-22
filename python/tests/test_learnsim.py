import json
import math
import random
from pathlib import Path
from typing import Any

import pytest

from lumen_lab.learnsim import metrics
from lumen_lab.learnsim.arms import STUBS, ThresholdArm, make_arm
from lumen_lab.learnsim.cli_runner import LumenCli, find_binary
from lumen_lab.learnsim.data import DEFAULT_SHARDS, Claim, load_pool, shipped_bacc, split
from lumen_lab.learnsim.labellers import HONEST, SPAMMER, T2, T3, Labeller, answer, build_pool
from lumen_lab.learnsim.pipeline import Config, Item, admit, simulate
from lumen_lab.learnsim.run import PRESETS, check_reproduction, evaluate, provenance, run_grid, write

ROOT = Path(__file__).resolve().parents[2]
SHARDS = ROOT / DEFAULT_SHARDS


def binary() -> str | None:
    try:
        return find_binary()
    except FileNotFoundError:
        return None


needs_binary = pytest.mark.skipif(binary() is None, reason="no lumen binary with `learn fit`")


@pytest.fixture(scope="module")
def pool() -> dict[str, list[Claim]]:
    return load_pool(SHARDS)


def test_no_learning_reproduces_the_shipped_dev_bacc(pool: dict[str, list[Claim]]) -> None:
    assert len(pool) == 11
    assert abs(shipped_bacc(pool) - 68.20) <= 0.1
    assert check_reproduction(SHARDS)["passes"]


def test_only_dev_shards_are_read(tmp_path: Path) -> None:
    shard = json.loads(next(SHARDS.glob("*.json")).read_text(encoding="utf-8"))
    shard["split"] = "test"
    (tmp_path / "x.json").write_text(json.dumps(shard), encoding="utf-8")
    with pytest.raises(ValueError, match="dev shards only"):
        load_pool(tmp_path)


def test_split_is_disjoint_by_document_and_seeded(pool: dict[str, list[Claim]]) -> None:
    a = split(pool, 0)
    b = split(pool, 0)
    c = split(pool, 1)
    assert [x.stream[:3] for x in a] == [x.stream[:3] for x in b]
    assert [x.eval[:3] for x in a] != [x.eval[:3] for x in c]
    for col in a:
        streams = {x.group for x in col.stream}
        assert not streams & {x.group for x in col.eval}
        assert not streams & {x.group for x in col.holdout}
        total = len(col.stream) + len(col.holdout) + len(col.eval)
        assert total == len(pool[col.name])
        assert len(col.stream) >= 209


def test_labeller_profiles() -> None:
    rng = random.Random(1)
    pool = build_pool(20, rng, spammer_share=0.1, adversary=T2, adversary_share=0.25)
    kinds = [p.kind for p in pool]
    assert kinds.count(T2) == 5
    assert kinds.count(SPAMMER) == 2
    assert kinds.count(HONEST) == 13
    flip = Labeller(T2, 0, 0)
    assert answer(flip, True, rng, True, 0, 0.6, 0.0) is False
    t3 = Labeller(T3, 0, 0, target=2)
    assert answer(t3, True, rng, True, 2, 0.6, 0.0) is False
    assert answer(t3, True, rng, True, 1, 0.6, 0.0) is True
    assert answer(t3, True, rng, False, 2, 0.6, 0.0) is True
    honest = Labeller(HONEST, 0.9, 0.9)
    controls = sum(answer(honest, True, rng, False, 0, 0.6, 0.0) for _ in range(4000)) / 4000
    natural = sum(answer(honest, True, rng, True, 0, 0.6, 0.4) for _ in range(4000)) / 4000
    assert controls > natural + 0.1


def test_metrics_basics() -> None:
    assert metrics.false_support_risk([0, 1, 1], [1, 1, 0]) == 0.5
    assert metrics.false_support_risk([0], [0]) is None
    assert not metrics.violation(0.04, 0.3)
    assert metrics.violation(0.2, 0.1)
    assert not metrics.violation(0.2, 0.2)
    curve = [(0.0, 60.0), (10.0, 62.0), (20.0, 64.0)]
    assert metrics.labels_to_target(curve, 63.0) == 15.0
    assert metrics.labels_to_target(curve, 70.0) == math.inf
    assert metrics.labels_to_target(curve, 59.0) == 0.0
    assert metrics.area_under([(0.0, 50.0), (200.0, 50.0)]) == 50.0
    assert metrics.detection_delay([10, 120, 400], 100) == 20.0
    assert metrics.detection_delay([10], 100) == math.inf
    assert metrics.false_alarms([10, 120], 100) == 1


def test_stubs_refuse_without_permission() -> None:
    for name in STUBS:
        with pytest.raises(ValueError, match="stub"):
            make_arm(name)
        assert make_arm(name, allow_stubs=True).stub
    with pytest.raises(ValueError, match="unknown"):
        make_arm("nope")


def test_threshold_arm_switches_only_with_evidence() -> None:
    arm = ThresholdArm("standin", False)
    arm.start(["a"])
    claims = [Claim("a", i, int(i % 2), 1, 0.9 if i % 2 else 0.1, i) for i in range(40)]
    assert arm.predict(0, claims[:2]) == [1, 1]
    moved = arm.ingest(0, {0: [(c, bool(c.label)) for c in claims]}, {})
    assert moved == {0: 1}
    assert arm.predict(0, claims[:2]) == [0, 1]
    assert arm.ingest(1, {0: []}, {}) == {}


@needs_binary
def test_pipeline_is_deterministic_and_trusts_two_agreeing_labellers(pool: dict[str, list[Claim]]) -> None:
    cli = LumenCli()
    cols = split(pool, 0, ["AggreFact-CNN", "Lfqa", "Wice"])
    cfg = Config(budget=None, sampler="active+audit", spammer_share=0.0, labellers=6)
    first = simulate(cols, cfg, cli)
    second = simulate(cols, cfg, cli)
    assert first.summary() == second.summary()
    summary = first.summary()
    assert summary["trusted"] > 0
    assert summary["trusted_error"] is not None
    assert summary["controls"] > 0


@needs_binary
def test_released_labels_stay_within_a_quarter_per_labeller(pool: dict[str, list[Claim]]) -> None:
    cli = LumenCli()
    cols = split(pool, 0, ["AggreFact-CNN", "Lfqa", "Wice"])
    cfg = Config(budget=None, sampler="active+audit", spammer_share=0.0, labellers=6)
    trace = simulate(cols, cfg, cli)
    summary: dict[str, Any] = trace.summary()
    assert summary["released"] > 0
    assert summary["max_labeller_share"] <= 0.25 + 1e-9
    assert 0 <= summary["deferred"] <= summary["trusted"]
    handed = sum(len(rows) for batch in trace.batches for rows in batch.trusted.values())
    assert handed >= summary["released"]


def test_admission_reads_only_the_waiting_part_of_the_cap() -> None:
    class Cap(LumenCli):
        def __init__(self) -> None:
            self.calls = 0

        def cap(self, rows: list[dict[str, object]]) -> dict[str, list[bool]]:
            return {"keep": [not row["fixed"] and float(str(row["order"])) < 0.5 for row in rows]}

    claim = Claim("c", 0, 1, 1, 0.5, 0)
    items = [Item(0, claim, 0.1, 0.1, True, False, 0.0, votes=[(0, True), (1, True)], trusted=True) for _ in range(6)]
    config = Config(seed=3)
    waiting = [2, 3, 4, 5]
    wanted = [n for n in waiting if random.Random(f"3:cap:{n}").random() < 0.5]
    assert admit(config, Cap(), items, [0, 1], waiting) == wanted
    assert admit(config, Cap(), items, [0, 1], []) == []


@needs_binary
def test_oracle_receives_the_served_truth(pool: dict[str, list[Claim]]) -> None:
    cli = LumenCli()
    cols = split(pool, 0, ["AggreFact-CNN", "Lfqa", "Wice"])
    trace = simulate(cols, Config(budget=None, sampler="random", labellers=6), cli)
    rows = evaluate(trace, cols, ["none", "oracle", "standin"], cli=cli)
    last = max(r["day"] for r in rows)
    final = {a: [r["bacc"] for r in rows if r["arm"] == a and r["day"] == last] for a in ("none", "oracle", "standin")}
    none = sum(final["none"]) / 3
    assert sum(final["oracle"]) / 3 >= none - 1.0
    first = [r for r in rows if r["arm"] == "none" and r["day"] == -1]
    assert all(r["labels"] == 0 for r in first)


@needs_binary
def test_smoke_grid_runs_and_is_reproducible() -> None:
    cli = LumenCli()
    spec = PRESETS["smoke"]
    assert spec["subsets"] and len(spec["subsets"]) == 3
    one = run_grid("smoke", SHARDS, cli)
    two = run_grid("smoke", SHARDS, cli)
    one.pop("wall_seconds")
    two.pop("wall_seconds")
    assert json.dumps(one, sort_keys=True) == json.dumps(two, sort_keys=True)
    assert any(v for v in one["adversary_impact"].values())


def test_provenance_is_repo_relative_and_names_the_run(tmp_path: Path) -> None:
    out = provenance(SHARDS, ["learnsim", "run", "--shards", str(SHARDS), "--out", "../benchmarks/results/x.json"])
    assert out["shards"] == DEFAULT_SHARDS
    assert out["shard_run"] == "48291373993"
    assert out["command"] == f"lumen-lab learnsim run --shards {DEFAULT_SHARDS} --out ../benchmarks/results/x.json"
    assert str(ROOT) not in json.dumps(out)
    target = tmp_path / "r.json"
    write(target, {"a": [1, 2]})
    assert target.read_text(encoding="utf-8") == '{"a":[1,2]}\n'


def test_control_difficulty_profile_lowers_control_accuracy() -> None:
    rng = random.Random(3)
    honest = Labeller(HONEST, 0.9, 0.9)
    easy = sum(answer(honest, True, rng, False, 0, 0.6, 0.0) for _ in range(4000)) / 4000
    matched = sum(answer(honest, True, rng, False, 0, 0.6, 0.6) for _ in range(4000)) / 4000
    assert easy > matched + 0.05
    assert Config().control_gap == 0.0 and Config().control_spread == 0.0


def test_band_edges_split_the_natural_difficulty_into_tertiles() -> None:
    from lumen_lab.learnsim.pipeline import band_of

    rng = random.Random(11)
    counts = [0, 0, 0]
    for _ in range(30000):
        counts[band_of(abs(rng.gauss(0, 0.5)))] += 1
    for n in counts:
        assert abs(n / 30000 - 1 / 3) < 0.02


def test_banded_payload_is_optional_and_leaves_the_plain_payload_alone() -> None:
    from lumen_lab.learnsim.pipeline import Item, fit_payload

    item = Item(0, Claim("s", 0, 1, 1, 0.5, 0), 0.0, 0.0, True, False, 0.6)
    item.votes.append((0, True))
    empty = {"tp": 0, "fn": 0, "tn": 0, "fp": 0}
    hard = {"tp": 0, "fn": 1, "tn": 0, "fp": 1}
    tallies = [[{"tp": 1, "fn": 0, "tn": 1, "fp": 0}, empty, hard]]
    controls = [{"tp": 1, "fn": 1, "tn": 1, "fp": 1}]
    plain, _ = fit_payload(Config(), [item], controls, 1)
    banded, _ = fit_payload(Config(banded=True), [item], controls, 1, tallies)
    assert "band" not in plain["items"][0] and "bands" not in plain["controls"][0]
    assert banded["items"][0]["band"] == 2
    assert banded["controls"][0]["bands"][2] == hard
    assert {k: v for k, v in banded["items"][0].items() if k != "band"} == plain["items"][0]


def test_h7_null_memory_as_good_as_the_labellers_fails_the_five_seed_bar_most_of_the_time() -> None:
    from lumen_lab.learnsim import h7_null

    found = h7_null.null_power(0.05, trials=60, seed=3)
    assert found["pass_five_of_five"] < 0.3
    assert found["ratio_q10"] < found["ratio_q50"] < found["ratio_q90"]
    assert h7_null.null_power(0.05, trials=20, seed=3) == h7_null.null_power(0.05, trials=20, seed=3)

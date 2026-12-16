import random
from typing import Any

import pytest

from lumen_lab.learnsim import s5b
from lumen_lab.learnsim.cli_runner import LumenCli, find_binary
from lumen_lab.learnsim.data import Claim, Collection
from lumen_lab.learnsim.pipeline import Item


def collection(n: int = 600, seed: int = 0) -> Collection:
    rng = random.Random(seed)
    claims = []
    for i in range(n):
        label = int(rng.random() < 0.6)
        score = min(max(rng.gauss(0.75 if label else 0.25, 0.18), 0.01), 0.99)
        claims.append(Claim("synthetic", i, label, int(score >= 0.5), score, i))
    return Collection("synthetic", claims[: n // 2], claims[n // 2 : 3 * n // 4], claims[3 * n // 4 :])


def test_repeats_redraw_only_pairs_that_already_arrived() -> None:
    col = collection()
    repeated = s5b.repeat_stream(col, 0)
    first: list[int] = []
    for claim in repeated.stream:
        if claim.index not in first:
            first.append(claim.index)
    assert first == [c.index for c in col.stream]
    assert len(repeated.stream) > 1.5 * len(col.stream)
    assert repeated.stream == s5b.repeat_stream(col, 0).stream
    assert repeated.eval == col.eval


def test_labels_that_disagree_are_not_remembered() -> None:
    yes = (True, 0.97, [(1, True), (2, True)])
    no = (False, 0.99, [(3, False)])
    assert s5b.entry_of([yes]) == {"supported": True, "supporting_blind": 2, "pessimistic": 0.97}
    assert s5b.entry_of([yes, no]) is None


def test_memory_knows_only_the_labels_it_had_on_the_day() -> None:
    claim = collection().stream[0]
    item = Item(0, claim, 0.02, 1.0, True, True, 0.0, votes=[(1, True), (2, False), (3, False)])
    item.history = [(2, "trusted", True, 0.96, 1), (5, "pending", None, 0.96, 2), (7, "trusted", False, 0.98, 3)]
    assert s5b.known_on(item, 2) is None
    assert s5b.known_on(item, 3) == (True, 0.96, [(1, True)])
    assert s5b.known_on(item, 6) is None
    assert s5b.known_on(item, 8) == (False, 0.98, [(1, True), (2, False), (3, False)])


def test_dropped_evidence_keeps_the_truth_and_looks_unsupported() -> None:
    col = collection()
    dropped_col, dropped = s5b.drop_evidence(col, 0)
    assert 0.1 < len(dropped) / len(col.stream) < 0.3
    for before, after in zip(col.stream, dropped_col.stream, strict=True):
        assert after.label == before.label
        assert after.pred == (0 if after.index in dropped else before.pred)


def test_the_stand_in_learner_moves_with_its_labels() -> None:
    assert s5b.fit_logistic([]) == (1.0, 0.0)
    loose = s5b.fit_logistic([(0.2, 1)] * 40 + [(0.8, 1)] * 10)
    strict = s5b.fit_logistic([(0.2, 0)] * 40 + [(0.8, 1)] * 10)
    at = s5b.logit(0.2)
    assert loose[0] * at + loose[1] > strict[0] * at + strict[1]


def test_routing_leaves_missing_evidence_out_of_the_checker() -> None:
    try:
        cli = LumenCli(find_binary())
        cli.memory([], [])
    except (FileNotFoundError, RuntimeError):
        pytest.skip("no lumen binary with `learn memory`")
    low = Claim("s", 0, 1, 0, 0.1, 0)
    plain = Claim("s", 1, 1, 0, 0.1, 1)
    agreed = Claim("s", 2, 0, 0, 0.1, 2)
    labels = [(low, True), (plain, True), (agreed, False)]
    assert s5b.training(cli, labels, {0}, True) == [(0.1, 0), (0.1, 1)]
    assert len(s5b.training(cli, labels, {0}, False)) == 3


def test_the_whole_run_works_on_a_synthetic_pool() -> None:
    try:
        cli = LumenCli(find_binary())
        cli.memory([], [])
    except (FileNotFoundError, RuntimeError):
        pytest.skip("no lumen binary with `learn memory`")
    col = collection(240)
    pool: dict[str, Any] = {"synthetic": [*col.stream, *col.holdout, *col.eval]}
    out7 = s5b.h7(pool, cli, [0])
    out9 = s5b.h9(pool, cli, [0])
    assert out7["budgets"]["all"]["runs"][0]["changed_without_repeats"] == 0
    assert out7["budgets"]["all"]["runs"][0]["repeats"] > 0
    gated = out7["budgets"]["all"]["runs"][0]["gated"]
    assert gated["changed"] <= out7["budgets"]["all"]["runs"][0]["changed"]
    assert gated["first_day"] is None or gated["audited_flips"] >= 8
    assert out9["checkpoints"]["all"]["pairs"] == 1

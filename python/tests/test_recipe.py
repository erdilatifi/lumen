import json
import random
from pathlib import Path

import pytest

from lumen_lab.learnsim.data import Claim, Collection
from lumen_lab.recipe import run
from lumen_lab.recipe.fitness import CAP_LABELS, score_curve
from lumen_lab.recipe.headroom import collection
from lumen_lab.recipe.search import QUERY_BUDGET, Thresholdout, search
from lumen_lab.recipe.space import BOUNDS, FAMILIES, FIXED, FORMAT, Recipe, artefact, family_of, mutate


def claims(rows: list[tuple[int, int]]) -> list[Claim]:
    return [Claim("x", i, label, pred, 0.9, i) for i, (label, pred) in enumerate(rows)]


def test_mutation_stays_in_bounds_and_changes_something() -> None:
    rng = random.Random(0)
    recipe = Recipe()
    changed = 0
    for _ in range(200):
        child = mutate(recipe, rng)
        changed += child != recipe
        for name, value in child.knobs().items():
            low, high = BOUNDS[name]
            assert low <= value <= high
        recipe = child
    assert changed > 150


def test_every_family_member_maps_back() -> None:
    assert sum(len(m) for m in FAMILIES.values()) == 11
    assert all(family_of(s) == name for name, members in FAMILIES.items() for s in members)
    assert family_of("other") is None


def test_labels_to_target_is_censored_by_a_violation_and_a_miss() -> None:
    rows = claims([(1, 1), (1, 0), (0, 0), (0, 0)])
    better = [1, 1, 0, 0]
    reached = score_curve(rows, [(10, [1, 0, 0, 0]), (20, better)], 90.0)
    assert 10 < reached.labels <= 20 and not reached.start_met
    assert score_curve(rows, [(10, [1, 0, 0, 0])], 99.0).labels == CAP_LABELS
    assert score_curve(rows, [(20, [1, 1, 1, 1])], 40.0).labels == CAP_LABELS
    assert score_curve(rows, [(20, better)], 50.0).start_met


def test_thresholdout_returns_training_values_until_they_disagree() -> None:
    quiet = Thresholdout("a", noise=0.0)
    assert quiet.answer(0.5, 0.51) == 0.5
    assert quiet.answer(0.5, 0.9) == 0.9
    spent = Thresholdout("b", budget=1)
    assert spent.answer(0.1, 0.1) is not None
    assert spent.answer(0.1, 0.1) is None


class Fake:
    def __init__(self) -> None:
        self.parts: set[str] = set()

    def mean(self, recipe: Recipe, names: object, seeds: object, part: str) -> tuple[float, float]:
        self.parts.add(part)
        return 100 - 1000 * recipe.eta, 50 + recipe.audit_p


def test_search_finds_a_better_recipe_and_never_reads_the_eval_slice() -> None:
    fake = Fake()
    found = search(fake, ["Lfqa", "Wice", "Reveal"], seeds=(0,), tag="t")
    assert found["winner"].eta > Recipe().eta
    assert set(found["domains"]) == {"rag-qa", "claim-check"}
    assert max(found["queries"].values()) <= QUERY_BUDGET
    assert fake.parts == {"stream", "holdout"}
    assert search(Fake(), ["Lfqa", "Wice", "Reveal"], seeds=(0,), tag="t")["winner"] == found["winner"]


class Tied:
    def mean(self, recipe: Recipe, names: object, seeds: object, part: str) -> tuple[float, float]:
        if part == "stream":
            return 0.0, 70.0
        return 0.0, 60.0 + random.Random(str(recipe)).random() * 20


class Overfit:
    def mean(self, recipe: Recipe, names: object, seeds: object, part: str) -> tuple[float, float]:
        if part == "stream":
            return 100 - 1000 * recipe.eta, 50.0
        return 100 + 20000 * recipe.eta, 50.0


def test_ties_and_holdout_contradictions_keep_the_shipped_recipe() -> None:
    for evaluator in (Tied(), Overfit()):
        for tag in ("a", "b", "c"):
            found = search(evaluator, ["Lfqa", "Wice", "Reveal"], seeds=(0,), tag=tag)
            assert found["winner"] == Recipe()
            assert all(r == Recipe() for r in found["domains"].values())
    assert set(search(Tied(), ["Lfqa"], seeds=(0,), tag="a")["queries"].values()) == {0}


def test_h8_passes_only_with_an_interval_above_zero() -> None:
    def cell(subset: str, first: float, second: float) -> dict[str, object]:
        return {
            "subset": subset,
            "first": {"labels": first, "aulc": 50.0, "start_met": False},
            "second": {"labels": second, "aulc": 50.0, "start_met": False},
        }

    assert run.judge([cell(n, 40, 10) for n in "abc"])["pass"]
    assert not run.judge([cell(n, 40, 40) for n in "abc"])["pass"]
    assert not run.judge([cell("a", 40, 10), cell("b", 10, 40)])["pass"]


def test_the_artefact_carries_what_the_store_checks() -> None:
    made = artefact(Recipe(), {"rag-qa": Recipe(eta=0.01)}, {"h8": "fail"})
    assert made["format"] == FORMAT and made["fixed"] == FIXED
    assert made["domains"]["rag-qa"]["eta"] == 0.01
    json.dumps(made)


def test_h8_runs_end_to_end_with_a_lumen_binary(tmp_path: Path) -> None:
    from lumen_lab.learnsim.cli_runner import find_binary

    try:
        binary = find_binary()
    except FileNotFoundError:
        pytest.skip("no lumen binary")
    rng = random.Random(0)
    pool = {
        name: [
            Claim(name, i, int(rng.random() < 0.6), int(rng.random() < 0.6), round(rng.random(), 3), i)
            for i in range(120)
        ]
        for name in ("Lfqa", "Wice")
    }
    collections = [Collection(n, c[:80], c[80:100], c[100:]) for n, c in pool.items()]
    from lumen_lab.learnsim.cli_runner import LumenCli
    from lumen_lab.recipe.fitness import Fitness

    cell = Fitness(collections, LumenCli(binary)).cell(Recipe(), "Lfqa", 0)
    assert set(cell) == {"stream", "holdout", "eval"}


def test_headroom_finds_the_cut_all_labels_choose_and_its_eval_gain() -> None:
    def part(offset: int) -> list[Claim]:
        rows = [(1, 1, 0.9), (1, 1, 0.95), (0, 1, 0.6), (0, 1, 0.65), (0, 0, 0.1), (1, 0, 0.2)]
        return [Claim("x", offset + i, label, pred, score, offset + i) for i, (label, pred, score) in enumerate(rows)]

    row = collection(Collection("x", part(0), part(10), part(20)))
    assert row["cut_from_all_labels"] == 0.9
    assert row["recorded"] < row["eval_at_that_cut"] == row["hindsight_best"]
    assert row["beats_margin"] and row["lowest_supported_score"] == 0.6

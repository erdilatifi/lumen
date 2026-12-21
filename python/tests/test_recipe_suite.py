import itertools
import random
from collections.abc import Callable
from dataclasses import replace

import pytest

from lumen_lab.capeval import recipe_suite as r


def walk(
    sampler: str,
    seed: int,
    space: dict[str, list[float]],
    start: dict[str, int],
    evaluate: Callable[[r.Point], float],
) -> None:
    rng = random.Random(f"{sampler}:{seed}")
    for _ in range(r.PROPOSALS):
        evaluate(tuple(rng.randrange(len(space[name])) for name in r.NAMES))


def test_an_arm_that_starts_at_its_target_is_rejected() -> None:
    surface = r.synthetic("interaction")
    best = min(surface.feasible(), key=lambda p: surface.values[p])
    with pytest.raises(r.InvalidArm):
        r.check_start(surface, best)
    flat = replace(surface, values=dict.fromkeys(surface.values, 0.5), held=surface.values)
    found = r.score(flat, walk, seeds=(1,))
    assert found["status"] == "invalid"
    assert "runs" not in found


@pytest.mark.parametrize("name", ["noisy", "interaction"])
def test_synthetic_surfaces_start_poor_and_have_a_known_optimum(name: str) -> None:
    surface = r.synthetic(name)
    assert surface.values[surface.start()] == surface.worst()
    assert surface.start() not in surface.broken
    assert surface.broken
    assert surface.optimum() == min(surface.values[p] for p in surface.values if p not in surface.broken)


def test_every_arm_gets_the_same_start_and_budget() -> None:
    surface = r.synthetic("noisy")
    start = surface.start()
    for arm in r.ARMS:
        probe = r.Probe(surface, 7)
        if arm == "lumen":
            r.run_lumen(probe, start)
        elif arm == "random":
            r.run_random(probe, start)
        else:
            r.run_model(arm, probe, start, walk)
        assert probe.order[0] == start
        assert len(probe.seen) == r.BUDGET


def test_probe_counts_distinct_reads_and_violations() -> None:
    surface = r.synthetic("interaction")
    probe = r.Probe(surface, 0)
    bad = sorted(surface.broken)[0]
    start = surface.start()
    probe.read(start)
    probe.read(start)
    assert probe.read(bad) == surface.worst()
    probe.read(start, "holdout")
    assert len(probe.seen) == 3
    assert probe.violations() == 1
    assert probe.best(2) == start


def test_lumen_recommends_its_elite_and_it_never_gets_worse_on_a_clean_surface() -> None:
    surface = r.synthetic("interaction")
    found = r.one(surface, "lumen", 3, walk)
    regret = [found["regret"][str(k)] for k in r.CHECKPOINTS]
    assert regret[0] >= regret[-1]
    assert regret[-1] < surface.values[surface.start()] - surface.optimum()


def test_score_compares_lumen_with_each_rival_at_each_checkpoint() -> None:
    found = r.score(r.synthetic("noisy"), walk, seeds=(1, 2, 3))
    assert found["status"] == "ok"
    assert [(v["rival"], v["evaluations"]) for v in found["versus"]] == list(
        itertools.product(r.ARMS[1:], r.CHECKPOINTS)
    )
    assert all(v["outcome"] in ("win", "tie", "loss") for v in found["versus"])


def test_recorded_rows_become_a_surface() -> None:
    rows = [
        {"point": [0, 0, 0, 0, 0], "stream": 0.2, "holdout": 0.3, "violated": False},
        {"point": [1, 0, 0, 0, 0], "stream": 0.1, "holdout": 0.1, "violated": True},
        {"point": [2, 0, 0, 0, 0], "stream": 0.9, "holdout": 0.8, "violated": False},
    ]
    surface = r.recorded(rows)
    assert surface.start() == (2, 0, 0, 0, 0)
    assert surface.optimum() == 0.2
    assert surface.observe((1, 0, 0, 0, 0), "stream", 0) == 0.9
    assert surface.snap(surface.recipe((2, 0, 0, 0, 0))) == (2, 0, 0, 0, 0)

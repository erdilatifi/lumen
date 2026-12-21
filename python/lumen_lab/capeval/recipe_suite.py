import argparse
import contextlib
import itertools
import random
from collections.abc import Callable, Sequence
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from dataclasses import dataclass, fields
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab.capeval import common, drift_suite, rivals
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import DEFAULT_SHARDS, load_pool, split
from lumen_lab.paths import ROOT
from lumen_lab.recipe.fitness import CAP_LABELS, Fitness
from lumen_lab.recipe.search import POPULATION, search
from lumen_lab.recipe.space import BOUNDS, Recipe

NAMES = tuple(f.name for f in fields(Recipe))
SEEDS = tuple(range(100, 130))
CHECKPOINTS = (5, 10, 20, 40)
BUDGET = 40
PROPOSALS = 2000
GENERATIONS = 100
ARMS = ("lumen", "random", "tpe", "gp")
NOISE_SD = 0.05
TARGET = (0.7, 0.3, 0.6, 0.2, 0.8)
WEIGHTS = (1.0, 0.8, 0.6, 0.4, 0.2)
AT_TARGET = 1e-9
RECORDED: dict[str, tuple[float, ...]] = {
    "prior_strength": (2.0, 10.0, 50.0),
    "accept_threshold": (0.95, 0.97, 0.99),
    "rereview": (0.05, 0.2, 0.4),
    "eta": (0.001, 0.005, 0.05),
    "audit_p": (0.02, 0.06, 0.1),
}

Point = tuple[int, ...]
Ask = Callable[[str, int, dict[str, list[float]], dict[str, int], Callable[[Point], float]], None]


class InvalidArm(Exception):
    pass


class BudgetSpent(Exception):
    pass


@dataclass(frozen=True)
class Surface:
    name: str
    space: dict[str, tuple[float, ...]]
    values: dict[Point, float]
    held: dict[Point, float]
    broken: frozenset[Point]
    noise: float = 0.0

    def feasible(self) -> list[Point]:
        return sorted(p for p in self.values if p not in self.broken)

    def optimum(self) -> float:
        return min(self.values[p] for p in self.feasible())

    def worst(self) -> float:
        return max(self.values[p] for p in self.feasible())

    def start(self) -> Point:
        found = max(self.feasible(), key=lambda p: self.values[p])
        check_start(self, found)
        return found

    def observe(self, point: Point, part: str, seed: int) -> float:
        if point in self.broken:
            return self.worst()
        value = (self.held if part == "holdout" else self.values)[point]
        if self.noise:
            rng = np.random.default_rng([seed, int(part == "holdout"), *point])
            value += float(rng.normal(0.0, self.noise))
        return value

    def recipe(self, point: Point) -> Recipe:
        return Recipe(**{name: self.space[name][i] for name, i in zip(NAMES, point, strict=True)})

    def snap(self, recipe: Recipe) -> Point:
        knobs = recipe.knobs()
        return tuple(
            min(range(len(self.space[name])), key=lambda i: abs(self.space[name][i] - knobs[name])) for name in NAMES
        )


def check_start(surface: Surface, start: Point) -> None:
    if surface.values[start] - surface.optimum() <= AT_TARGET:
        raise InvalidArm(f"{surface.name}: the start is already at the optimum")


class Probe:
    def __init__(self, surface: Surface, seed: int) -> None:
        self.surface = surface
        self.seed = seed
        self.seen: dict[tuple[Point, str], float] = {}
        self.order: list[Point] = []

    def read(self, point: Point, part: str = "stream") -> float:
        key = (point, part)
        if key not in self.seen:
            if len(self.seen) >= BUDGET:
                raise BudgetSpent
            self.seen[key] = self.surface.observe(point, part, self.seed)
            self.order.append(point)
        return self.seen[key]

    def violations(self) -> int:
        return sum(p in self.surface.broken for p in self.order)

    def best(self, checkpoint: int) -> Point:
        found = [p for p in self.order[:checkpoint] if p not in self.surface.broken]
        return min(found, key=lambda p: self.seen[p, "stream"])


class Lumen:
    def __init__(self, probe: Probe) -> None:
        self.probe = probe
        self.elites: list[tuple[int, Point]] = []

    def mean(self, recipe: Recipe, names: Sequence[str], seeds: Sequence[int], part: str) -> tuple[float, float]:
        return self.probe.read(self.probe.surface.snap(recipe), part) * CAP_LABELS, 0.0

    def watch(self, recipe: Recipe) -> None:
        self.elites.append((len(self.probe.seen), self.probe.surface.snap(recipe)))

    def elite(self, checkpoint: int) -> Point:
        return [point for count, point in self.elites if count <= checkpoint][-1]


def run_lumen(probe: Probe, start: Point) -> Callable[[int], Point]:
    arm = Lumen(probe)
    probe.read(start)
    with contextlib.suppress(BudgetSpent):
        search(
            arm,
            ["surface"],
            (0,),
            f"{probe.surface.name}:{probe.seed}",
            POPULATION,
            GENERATIONS,
            probe.surface.recipe(start),
            arm.watch,
        )
    return arm.elite


def run_random(probe: Probe, start: Point) -> Callable[[int], Point]:
    rest = sorted(p for p in probe.surface.values if p != start)
    random.Random(f"random:{probe.surface.name}:{probe.seed}").shuffle(rest)
    probe.read(start)
    with contextlib.suppress(BudgetSpent):
        for point in rest:
            probe.read(point)
    return probe.best


def optuna_ask(
    sampler: str, seed: int, space: dict[str, list[float]], start: dict[str, int], evaluate: Callable[[Point], float]
) -> None:
    rivals.Rival("suite").optimise(
        {"space": space, "sampler": sampler, "seed": seed, "trials": PROPOSALS, "start": start, "indexed": True},
        lambda knobs: evaluate(tuple(int(knobs[name]) for name in NAMES)),
    )


def run_model(sampler: str, probe: Probe, start: Point, ask: Ask) -> Callable[[int], Point]:
    space = {name: list(values) for name, values in probe.surface.space.items()}
    probe.read(start)
    with contextlib.suppress(BudgetSpent):
        ask(sampler, probe.seed, space, dict(zip(NAMES, start, strict=True)), probe.read)
    return probe.best


def one(surface: Surface, arm: str, seed: int, ask: Ask) -> dict[str, Any]:
    start = surface.start()
    probe = Probe(surface, seed)
    if arm == "lumen":
        recommend = run_lumen(probe, start)
    elif arm == "random":
        recommend = run_random(probe, start)
    else:
        recommend = run_model(arm, probe, start, ask)
    optimum = surface.optimum()
    return {
        "seed": seed,
        "regret": {str(k): surface.values[recommend(k)] - optimum for k in CHECKPOINTS},
        "violations": probe.violations(),
        "evaluations": len(probe.seen),
    }


def score(surface: Surface, ask: Ask, seeds: Sequence[int] = SEEDS, workers: int = 4) -> dict[str, Any]:
    try:
        start = surface.start()
    except InvalidArm as error:
        return {"surface": surface.name, "status": "invalid", "detail": str(error)}
    with ThreadPoolExecutor(workers) as pool:
        runs = {arm: list(pool.map(lambda s, a=arm: one(surface, a, s, ask), seeds)) for arm in ARMS}
    versus = []
    for rival, k in itertools.product(ARMS[1:], CHECKPOINTS):
        differences = [
            theirs["regret"][str(k)] - ours["regret"][str(k)]
            for ours, theirs in zip(runs["lumen"], runs[rival], strict=True)
        ]
        interval = drift_suite.paired_interval(differences)
        versus.append(
            {
                "rival": rival,
                "evaluations": k,
                "difference": float(np.mean(differences)),
                "interval": interval,
                "outcome": drift_suite.outcome(interval),
            }
        )
    return {
        "surface": surface.name,
        "status": "ok",
        "start_regret": surface.values[start] - surface.optimum(),
        "summary": {
            arm: {
                "regret": {str(k): float(np.mean([r["regret"][str(k)] for r in found])) for k in CHECKPOINTS},
                "violations": float(np.mean([r["violations"] for r in found])),
            }
            for arm, found in runs.items()
        },
        "versus": versus,
        "runs": runs,
    }


def synthetic_space() -> dict[str, tuple[float, ...]]:
    default = Recipe().knobs()
    return {
        name: tuple(sorted({round(low + (high - low) * i / 5, 6) for i in range(6)} | {default[name]}))
        for name, (low, high) in BOUNDS.items()
    }


def synthetic(name: str) -> Surface:
    space = synthetic_space()
    values = {}
    broken = set()
    for point in itertools.product(*(range(len(space[n])) for n in NAMES)):
        u = [(space[n][i] - BOUNDS[n][0]) / (BOUNDS[n][1] - BOUNDS[n][0]) for n, i in zip(NAMES, point, strict=True)]
        square = [(a - t) ** 2 for a, t in zip(u, TARGET, strict=True)]
        if name == "noisy":
            values[point] = sum(w * s for w, s in zip(WEIGHTS, square, strict=True))
        else:
            values[point] = 4 * (u[0] - u[1]) ** 2 + 2 * (u[2] + u[3] - 1) ** 2 + 0.5 * sum(square)
        if u[3] > 0.75 and u[1] < 0.25:
            broken.add(point)
    return Surface(name, space, values, values, frozenset(broken), NOISE_SD if name == "noisy" else 0.0)


_fitness: list[Fitness] = []


def _load(binary: str, smoke: bool) -> None:
    pool = load_pool(ROOT / DEFAULT_SHARDS)
    if smoke:
        pool = {name: pool[name][:150] for name in list(pool)[:2]}
    _fitness.append(Fitness(split(pool, 0), LumenCli(binary)))


def _measure(point: Point) -> tuple[Point, dict[str, Any]]:
    fitness = _fitness[0]
    recipe = Recipe(**{name: RECORDED[name][i] for name, i in zip(NAMES, point, strict=True)})
    cells = [fitness.cell(recipe, name, 0) for name in fitness.collections]
    out: dict[str, Any] = {"violated": any(c[part].violated for c in cells for part in ("stream", "holdout"))}
    for part in ("stream", "holdout"):
        labels = float(np.mean([c[part].labels for c in cells]))
        area = float(np.mean([c[part].aulc for c in cells]))
        out[part] = labels / CAP_LABELS + 0.01 * (1 - area / 100)
    return point, out


def record(binary: str, smoke: bool, workers: int = 4) -> list[dict[str, Any]]:
    points = list(itertools.product(*(range(len(RECORDED[n])) for n in NAMES)))
    if smoke:
        points = points[:: len(points) // 8]
    with ProcessPoolExecutor(workers, initializer=_load, initargs=(binary, smoke)) as pool:
        return [{"point": list(point), **found} for point, found in pool.map(_measure, points)]


def recorded(rows: Sequence[dict[str, Any]]) -> Surface:
    return Surface(
        "recorded",
        RECORDED,
        {tuple(r["point"]): r["stream"] for r in rows},
        {tuple(r["point"]): r["holdout"] for r in rows},
        frozenset(tuple(r["point"]) for r in rows if r["violated"]),
    )


def main(argv: Sequence[str] | None = None) -> None:
    parser = argparse.ArgumentParser(prog="recipe_suite")
    parser.add_argument("--lumen", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--smoke", action="store_true")
    args = parser.parse_args(argv)
    args.out.mkdir(parents=True, exist_ok=True)
    rows = record(args.lumen, args.smoke)
    common.write_json(args.out / "recorded-grid.json", {**drift_suite.header(), "smoke": args.smoke, "points": rows})
    surfaces = [recorded(rows), synthetic("noisy"), synthetic("interaction")]
    if args.smoke:
        surfaces = [surfaces[0], synthetic("noisy")]
    seeds = SEEDS[:2] if args.smoke else SEEDS
    found = [score(surface, optuna_ask, seeds) for surface in surfaces]
    common.write_json(args.out / "recipe.json", {**drift_suite.header(), "smoke": args.smoke, "surfaces": found})


if __name__ == "__main__":
    main()

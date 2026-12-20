import math
import statistics
from collections.abc import Sequence
from concurrent.futures import ProcessPoolExecutor
from concurrent.futures.process import BrokenProcessPool
from pathlib import Path
from typing import Any

from lumen_lab import memcap
from lumen_lab.capeval import common, compare, rivals, stats
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import split
from lumen_lab.recipe.fitness import CAP_LABELS, Fitness
from lumen_lab.recipe.search import GENERATIONS, POPULATION, SEEDS, search
from lumen_lab.recipe.space import BOUNDS, Recipe

SAMPLERS = ("tpe", "random")
STEPS = 6


def space() -> dict[str, list[float]]:
    default = Recipe().knobs()
    out = {}
    for name, (low, high) in BOUNDS.items():
        values = {round(low + (high - low) * i / (STEPS - 1), 6) for i in range(STEPS)}
        out[name] = sorted(values | {default[name]})
    return out


def held_labels(fitness: Fitness, recipe: Recipe, held: str, seeds: Sequence[int]) -> float:
    values = [fitness.cell(recipe, held, seed)["eval"].labels for seed in seeds]
    return stats.mean([math.inf if v >= CAP_LABELS else v for v in values])


def fold(job: tuple[str, str, dict[str, Any]]) -> dict[str, Any]:
    held, binary, options = job
    collections = split(compare.pool(options["smoke"]), 0)
    fitness = Fitness(collections, LumenCli(binary))
    names = [c.name for c in collections if c.name != held]
    seeds, eval_seeds = tuple(options["seeds"]), tuple(options["eval_seeds"])
    found = search(fitness, names, seeds, held, options["population"], options["generations"])
    out: dict[str, Any] = {
        "held": held,
        "evaluated": found["evaluated"],
        "lumen": held_labels(fitness, found["winner"], held, eval_seeds),
        "rivals": {},
    }
    runner = rivals.Rival("classic")
    for sampler in SAMPLERS:
        try:
            reply = runner.optimise(
                {
                    "space": space(),
                    "sampler": sampler,
                    "seed": 0,
                    "trials": int(found["evaluated"]),
                    "start": Recipe().knobs(),
                },
                lambda knobs: fitness.mean(Recipe(**knobs), names, seeds, "stream")[0],
            )
        except rivals.NotRun as error:
            out["rivals"][sampler] = rivals.not_run(sampler, error)
            continue
        out["rivals"][sampler] = {"value": held_labels(fitness, Recipe(**reply["best"]), held, eval_seeds)}
    return out


def finite(value: float) -> float | None:
    return None if math.isinf(value) else value


def run(binary: str, out: Path, smoke: bool, workers: int = 4) -> dict[str, Any]:
    provenance = common.Provenance("recipe", (), smoke)
    names = [c.name for c in split(compare.pool(smoke), 0)]
    options = {
        "smoke": smoke,
        "seeds": (0,) if smoke else SEEDS,
        "eval_seeds": (0,) if smoke else common.SEEDS,
        "population": 2 if smoke else POPULATION,
        "generations": 1 if smoke else GENERATIONS,
    }
    jobs = [(held, binary, options) for held in (names[:2] if smoke else names)]
    provenance.stage("folds", len(jobs))
    done = []
    if smoke or workers <= 1:
        for job in jobs:
            done.append(fold(job))
            provenance.tick()
    else:
        watch = memcap.Watch()
        try:
            with ProcessPoolExecutor(workers) as pool:
                for found in pool.map(fold, jobs):
                    done.append(found)
                    provenance.tick()
        except BrokenProcessPool as error:
            if watch.kills():
                raise memcap.OverBudget("a recipe fold was killed: it fails the laptop limit") from error
            raise
    lumen = {f["held"]: f["lumen"] for f in done}
    entries: list[dict[str, Any]] = []
    for sampler in SAMPLERS:
        failed = next((f["rivals"][sampler] for f in done if "status" in f["rivals"][sampler]), None)
        if failed is not None:
            entries.append(failed)
            continue
        found = {f["held"]: f["rivals"][sampler]["value"] for f in done}
        entries.append(
            {
                "name": f"optuna_{sampler}",
                "status": "ok",
                "value": statistics.median(found.values()),
                "units": found,
            }
        )

    def strata(best: Any) -> dict[str, list[stats.Unit]]:
        return {"folds": [(lumen[k], best["units"][k]) for k in sorted(lumen)]}

    folds = {"folds": sorted(lumen)}

    result = compare.comparison(
        "H-I",
        "median held-out labels-to-target over folds",
        10,
        False,
        {"value": statistics.median(lumen.values()), "safe": True},
        entries,
        strata,
        statistics.median,
        {
            "folds": [
                {
                    "held": f["held"],
                    "evaluated": f["evaluated"],
                    "lumen": finite(f["lumen"]),
                    "rivals": {k: finite(v["value"]) for k, v in f["rivals"].items() if "value" in v},
                }
                for f in done
            ]
        },
        ["Optuna searches a grid of six values per knob inside the recipe bounds, plus the default."],
        clusters=folds,
    )
    return compare.write(out, "recipe", [result], provenance)

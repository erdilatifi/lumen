import argparse
import hashlib
import json
import platform
import random
import statistics
import sys
import time
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from typing import Any

from lumen_lab.learnsim.cli_runner import LumenCli, find_binary
from lumen_lab.learnsim.data import DEFAULT_SHARDS, load_pool, split
from lumen_lab.recipe import gate, headroom
from lumen_lab.recipe.fitness import CAP_LABELS, Fitness
from lumen_lab.recipe.search import GENERATIONS, POPULATION, SEEDS, search
from lumen_lab.recipe.space import Recipe, artefact

ROOT = Path(__file__).resolve().parents[3]
EVAL_SEEDS = (0, 1, 2, 3, 4)
RESAMPLES = 1000
RESULTS = "benchmarks/results/recipe/linux-h8.json"
ARTEFACT = "benchmarks/results/recipe/linux-recipe.json"


def peak_mb() -> dict[str, float] | None:
    if sys.platform == "win32":
        return None
    import resource

    own = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    child = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    return {"python": round(own / 1024, 1), "lumen": round(child / 1024, 1)}


def relative(path: Path) -> str:
    resolved = path.resolve()
    return resolved.relative_to(ROOT).as_posix() if resolved.is_relative_to(ROOT) else path.name


def fold(job: tuple[str | None, str, str, tuple[int, ...], tuple[int, ...], int, int]) -> dict[str, Any]:
    held, shards, binary, seeds, eval_seeds, population, generations = job
    pool = load_pool(Path(shards))
    collections = split(pool, 0)
    fitness = Fitness(collections, LumenCli(binary))
    names = [c.name for c in collections if c.name != held]
    found = search(fitness, names, seeds, held or "all", population, generations)
    out: dict[str, Any] = {
        "held_out": held,
        "winner": found["winner"].knobs(),
        "domains": {k: v.knobs() for k, v in found["domains"].items()},
        "history": found["history"],
        "queries": found["queries"],
        "evaluated": found["evaluated"],
    }
    if held is not None:
        cells = []
        for seed in eval_seeds:
            first = fitness.cell(Recipe(), held, seed)["eval"]
            second = fitness.cell(found["winner"], held, seed)["eval"]
            cells.append(
                {
                    "subset": held,
                    "seed": seed,
                    "first": {"labels": first.labels, "aulc": first.aulc, "start_met": first.start_met},
                    "second": {"labels": second.labels, "aulc": second.aulc, "start_met": second.start_met},
                }
            )
        out["cells"] = cells
    out["peak_mb"] = peak_mb()
    return out


def cluster_interval(groups: dict[str, list[float]], seed: int = 0) -> tuple[float, float]:
    rng = random.Random(f"recipe-h8:{seed}")
    names = sorted(groups)
    means = []
    for _ in range(RESAMPLES):
        drawn = [value for name in rng.choices(names, k=len(names)) for value in groups[name]]
        means.append(sum(drawn) / len(drawn))
    means.sort()
    return means[int(0.025 * RESAMPLES)], means[int(0.975 * RESAMPLES) - 1]


def judge(cells: list[dict[str, Any]]) -> dict[str, Any]:
    gain: dict[str, list[float]] = {}
    area: dict[str, list[float]] = {}
    for cell in cells:
        gain.setdefault(cell["subset"], []).append(cell["first"]["labels"] - cell["second"]["labels"])
        area.setdefault(cell["subset"], []).append(cell["second"]["aulc"] - cell["first"]["aulc"])
    flat = [v for values in gain.values() for v in values]
    low, high = cluster_interval(gain)
    areas = [v for values in area.values() for v in values]
    return {
        "cells": len(cells),
        "mean_labels_saved": sum(flat) / len(flat),
        "ci": [low, high],
        "pass": low > 0,
        "median_first": statistics.median(c["first"]["labels"] for c in cells),
        "median_second": statistics.median(c["second"]["labels"] for c in cells),
        "censored_first": sum(c["first"]["labels"] >= CAP_LABELS for c in cells),
        "censored_second": sum(c["second"]["labels"] >= CAP_LABELS for c in cells),
        "met_before_any_label": sum(c["first"]["start_met"] for c in cells),
        "mean_aulc_gain": sum(areas) / len(areas),
        "aulc_ci": list(cluster_interval(area, 1)),
    }


def write(path: Path, value: dict[str, Any]) -> str:
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(value, indent=1, sort_keys=True) + "\n"
    path.write_text(text, encoding="utf-8", newline="\n")
    return hashlib.sha256(text.encode()).hexdigest()


def h8(
    shards: Path,
    binary: str,
    out: Path,
    recipe_out: Path,
    seeds: tuple[int, ...] = SEEDS,
    eval_seeds: tuple[int, ...] = EVAL_SEEDS,
    population: int = POPULATION,
    generations: int = GENERATIONS,
    workers: int = 4,
    held_out: list[str] | None = None,
) -> dict[str, Any]:
    started = time.time()
    names = [c.name for c in split(load_pool(shards), 0)]
    folds: list[str | None] = [*(held_out if held_out is not None else names), None]
    jobs = [(held, str(shards), binary, seeds, eval_seeds, population, generations) for held in folds]
    if workers > 1:
        with ProcessPoolExecutor(workers) as pool:
            done = list(pool.map(fold, jobs))
    else:
        done = [fold(job) for job in jobs]
    cells = [cell for row in done for cell in row.get("cells", [])]
    shipped = done[-1]
    verdict = judge(cells)
    results: dict[str, Any] = {
        "command": "lumen-lab recipe h8",
        "prereg": "docs/prereg/2026-12-16-recipe-h8.md",
        "shards": relative(shards),
        "platform": platform.system(),
        "seeds": list(seeds),
        "eval_seeds": list(eval_seeds),
        "population": population,
        "generations": generations,
        "h8": verdict,
        "folds": done,
        "wall_seconds": round(time.time() - started),
    }
    digest = write(out, results)
    evidence = {
        "h8": "pass" if verdict["pass"] else "fail",
        "results": RESULTS,
        "sha256": digest,
    }
    domains = {name: Recipe(**knobs) for name, knobs in shipped["domains"].items()}
    write(recipe_out, artefact(Recipe(**shipped["winner"]), domains, evidence))
    return results


def cmd_h8(args: argparse.Namespace) -> None:
    results = h8(
        ROOT / args.shards,
        args.lumen or find_binary(),
        Path(args.out),
        Path(args.recipe_out),
        workers=args.workers,
    )
    print(json.dumps(results["h8"], indent=1, sort_keys=True))


def cmd_headroom(args: argparse.Namespace) -> None:
    value = headroom.headroom(ROOT / args.shards)
    value["shards"] = relative(ROOT / args.shards)
    headroom.write(Path(args.out), value)
    print(json.dumps({k: value[k] for k in ("beats_margin", "hindsight_beats_margin")}, sort_keys=True))


def cmd_gate(args: argparse.Namespace) -> None:
    value = gate.gate(ROOT / args.items)
    value["items"] = relative(ROOT / args.items)
    value["run"] = args.run
    headroom.write(Path(args.out), value)
    print(
        json.dumps({k: value[k] for k in ("subsets_above_margin", "passes", "hindsight_beats_margin")}, sort_keys=True)
    )


def register(sub: Any) -> None:
    parser = sub.add_parser("recipe", help="recipe evolution (docs/prereg/2026-12-16-recipe-h8.md)")
    inner = parser.add_subparsers(required=True)
    p = inner.add_parser("h8", help="search recipes leave-one-subset-out and evaluate H8")
    p.add_argument("--shards", default=DEFAULT_SHARDS)
    p.add_argument("--lumen", default=None, help="path to a lumen binary; defaults to LUMEN_BIN")
    p.add_argument("--out", default=str(ROOT / RESULTS))
    p.add_argument("--recipe-out", default=str(ROOT / ARTEFACT))
    p.add_argument("--workers", type=int, default=4)
    p.set_defaults(func=cmd_h8)
    q = inner.add_parser("headroom", help="how much any acceptance cut can gain on each eval slice")
    q.add_argument("--shards", default=DEFAULT_SHARDS)
    q.add_argument("--out", default=str(ROOT / headroom.RESULTS))
    q.set_defaults(func=cmd_headroom)
    g = inner.add_parser("gate", help="gate G-R1, headroom of the adapter score in the Stage 7b item file")
    g.add_argument("--items", default=gate.ITEMS)
    g.add_argument("--run", type=int, default=gate.RUN, help="id of the run that wrote the item file")
    g.add_argument("--out", default=str(ROOT / gate.RESULTS))
    g.set_defaults(func=cmd_gate)

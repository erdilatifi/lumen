import math
import random
from collections.abc import Callable, Sequence
from typing import Any, Protocol

from lumen_lab.recipe.fitness import CAP_LABELS
from lumen_lab.recipe.space import Recipe, family_of, mutate

POPULATION = 8
GENERATIONS = 4
SEEDS = (0, 1, 2)
THRESHOLD = 0.02
NOISE = 0.01
QUERY_BUDGET = 20


class Evaluator(Protocol):
    def mean(self, recipe: Recipe, names: Sequence[str], seeds: Sequence[int], part: str) -> tuple[float, float]: ...


class Thresholdout:
    def __init__(self, seed: str, budget: int = QUERY_BUDGET, noise: float = NOISE) -> None:
        self.rng = random.Random(seed)
        self.budget = budget
        self.noise = noise
        self.used = 0

    def laplace(self, scale: float) -> float:
        u = self.rng.random() - 0.5
        return -scale * math.copysign(1.0, u) * math.log(max(1.0 - 2.0 * abs(u), 1e-300))

    def answer(self, train: float, holdout: float) -> float | None:
        if self.used >= self.budget:
            return None
        self.used += 1
        barrier = THRESHOLD + self.laplace(2 * self.noise)
        if abs(train - holdout) > barrier + self.laplace(4 * self.noise):
            return holdout + self.laplace(self.noise)
        return train


class Guard:
    def __init__(
        self,
        evaluator: Evaluator,
        names: Sequence[str],
        seeds: Sequence[int],
        tag: str,
        watch: Callable[[Recipe], None] | None = None,
    ) -> None:
        self.watch = watch
        self.evaluator = evaluator
        self.names = list(names)
        self.seeds = seeds
        self.holdout = Thresholdout(tag)
        self.elite: Recipe | None = None
        self.seen: set[Recipe] = set()

    def fitness(self, recipe: Recipe, part: str) -> tuple[float, float]:
        labels, aulc = self.evaluator.mean(recipe, self.names, self.seeds, part)
        return labels / CAP_LABELS, -aulc / 100

    def train(self, recipe: Recipe) -> tuple[float, float]:
        return self.fitness(recipe, "stream")

    def crown(self, recipe: Recipe) -> None:
        self.elite = recipe
        if self.watch:
            self.watch(recipe)

    def offer(self, recipe: Recipe) -> None:
        if recipe in self.seen:
            return
        self.seen.add(recipe)
        if self.elite is None:
            self.crown(recipe)
            return
        mine, theirs = self.train(recipe), self.train(self.elite)
        axis = 0 if mine[0] != theirs[0] else 1
        change = mine[axis] - theirs[axis]
        if change >= 0:
            return
        held = self.fitness(recipe, "holdout")[axis] - self.fitness(self.elite, "holdout")[axis]
        answer = self.holdout.answer(change, held)
        if answer is not None and answer < 0:
            self.crown(recipe)


def search(
    evaluator: Evaluator,
    names: Sequence[str],
    seeds: Sequence[int] = SEEDS,
    tag: str = "all",
    population: int = POPULATION,
    generations: int = GENERATIONS,
    start: Recipe | None = None,
    watch: Callable[[Recipe], None] | None = None,
) -> dict[str, Any]:
    rng = random.Random(f"recipe:{tag}")
    default = start or Recipe()
    families: dict[str, list[str]] = {}
    for name in names:
        family = family_of(name)
        if family:
            families.setdefault(family, []).append(name)
    guards = {"overall": Guard(evaluator, names, seeds, f"{tag}:overall", watch)}
    guards.update({f: Guard(evaluator, members, seeds, f"{tag}:{f}") for f, members in families.items()})
    for guard in guards.values():
        guard.offer(default)
    members = [default]
    while len(members) < population:
        child = mutate(default, rng)
        if child not in members:
            members.append(child)
    history = []
    for generation in range(generations):
        overall = guards["overall"]
        ranked = sorted(members, key=lambda r: (overall.train(r), r))
        for guard in guards.values():
            guard.offer(min(members, key=lambda r: (guard.train(r), r)))
        history.append(
            {
                "generation": generation,
                "best": ranked[0].knobs(),
                "labels": overall.train(ranked[0])[0] * CAP_LABELS,
                "aulc": -overall.train(ranked[0])[1] * 100,
            }
        )
        survivors = ranked[: population // 2]
        members = list(survivors)
        attempts = 0
        while len(members) < population and attempts < 100:
            attempts += 1
            child = mutate(rng.choice(survivors), rng)
            if child not in members:
                members.append(child)
    elites = {name: guard.elite for name, guard in guards.items() if guard.elite}
    winner = elites.pop("overall", default)
    return {
        "winner": winner,
        "domains": elites,
        "history": history,
        "queries": {name: guard.holdout.used for name, guard in guards.items()},
        "evaluated": len(guards["overall"].seen),
    }

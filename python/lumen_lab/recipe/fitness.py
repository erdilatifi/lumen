import math
from collections.abc import Sequence
from dataclasses import dataclass

from lumen_lab.aggrefact import balanced_accuracy
from lumen_lab.learnsim import metrics
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim, Collection
from lumen_lab.learnsim.l1 import L1Arm
from lumen_lab.learnsim.pipeline import Config, Trace, simulate
from lumen_lab.recipe.space import Recipe

CAP_LABELS = 200.0
BUDGET = 10
DAY_CLAIMS = 50
SLICES = ("stream", "holdout", "eval")
MARGIN = 1.0


@dataclass(frozen=True)
class Score:
    labels: float
    aulc: float
    start_met: bool
    violated: bool = False


def config(recipe: Recipe, seed: int) -> Config:
    return Config(
        seed=seed,
        budget=BUDGET,
        sampler="active+audit",
        day_claims=DAY_CLAIMS,
        audit_p=recipe.audit_p,
        prior_strength=recipe.prior_strength,
        threshold=recipe.accept_threshold,
        rereview=recipe.rereview,
    )


def bacc(claims: list[Claim], preds: Sequence[int]) -> float:
    value = balanced_accuracy([c.label for c in claims], list(preds))
    return 50.0 if value is None else 100 * value


def drive(trace: Trace, arm: L1Arm, col: Collection) -> list[tuple[int, dict[str, list[int]]]]:
    arm.start([col.name])
    count = 0
    snapshots = []
    for batch in trace.batches:
        arm.observe(batch.day, batch.arrivals)
        arm.audit(batch.audit)
        count += len((batch.served if arm.truth else batch.trusted)[0])
        arm.ingest(batch.day, batch.trusted, batch.served)
        snapshots.append((count, {name: arm.predict(0, getattr(col, name)) for name in SLICES}))
    return snapshots


def score_curve(claims: list[Claim], snapshots: list[tuple[int, list[int]]], target: float) -> Score:
    truth = [c.label for c in claims]
    base = [c.pred for c in claims]
    start = bacc(claims, base)
    baseline = metrics.false_support_risk(truth, base)
    curve = [(0.0, start)] + [(float(n), bacc(claims, preds)) for n, preds in snapshots]
    violated = any(metrics.violation(metrics.false_support_risk(truth, preds), baseline) for _, preds in snapshots)
    reached = metrics.labels_to_target(curve, target)
    labels = CAP_LABELS if violated or math.isinf(reached) else min(reached, CAP_LABELS)
    return Score(labels, metrics.area_under(curve, int(CAP_LABELS)), not violated and start >= target, violated)


class Fitness:
    def __init__(self, collections: list[Collection], cli: LumenCli) -> None:
        self.collections = {c.name: c for c in collections}
        self.cli = cli
        self.cells: dict[tuple[Recipe, str, int], dict[str, Score]] = {}
        self.targets: dict[tuple[str, int], dict[str, float]] = {}

    def target(self, name: str, seed: int) -> dict[str, float]:
        key = (name, seed)
        if key not in self.targets:
            col = self.collections[name]
            default = Recipe()
            trace = simulate([col], config(default, seed), self.cli)
            snapshots = drive(trace, L1Arm("oracle", self.cli, truth=True, eta=default.eta), col)
            self.targets[key] = {part: bacc(getattr(col, part), snapshots[-1][1][part]) - MARGIN for part in SLICES}
        return self.targets[key]

    def cell(self, recipe: Recipe, name: str, seed: int) -> dict[str, Score]:
        key = (recipe, name, seed)
        if key not in self.cells:
            col = self.collections[name]
            target = self.target(name, seed)
            trace = simulate([col], config(recipe, seed), self.cli)
            snapshots = drive(trace, L1Arm("l1", self.cli, eta=recipe.eta), col)
            self.cells[key] = {
                part: score_curve(getattr(col, part), [(n, p[part]) for n, p in snapshots], target[part])
                for part in SLICES
            }
        return self.cells[key]

    def mean(self, recipe: Recipe, names: Sequence[str], seeds: Sequence[int], part: str) -> tuple[float, float]:
        scores = [self.cell(recipe, name, seed)[part] for name in names for seed in seeds]
        return (
            sum(s.labels for s in scores) / len(scores),
            sum(s.aulc for s in scores) / len(scores),
        )

import itertools
import math
from typing import Protocol

from lumen_lab.aggrefact import balanced_accuracy
from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim
from lumen_lab.learnsim.l1 import L1Arm

MIN_LABELS = 20
MIN_CLASS = 5
SWITCH_P = 0.05


class Arm(Protocol):
    name: str
    stub: bool

    def start(self, collections: list[str]) -> None: ...

    def observe(self, day: int, arrivals: dict[int, list[Claim]]) -> None: ...

    def audit(self, drawn: dict[int, set[int]]) -> None: ...

    def ingest(
        self, day: int, trusted: dict[int, list[tuple[Claim, bool]]], served: dict[int, list[tuple[Claim, bool]]]
    ) -> dict[int, int]: ...

    def predict(self, collection: int, claims: list[Claim]) -> list[int]: ...

    def alarm(self) -> bool: ...


class NoLearning:
    name = "none"
    stub = False

    def start(self, collections: list[str]) -> None:
        return None

    def observe(self, day: int, arrivals: dict[int, list[Claim]]) -> None:
        return None

    def audit(self, drawn: dict[int, set[int]]) -> None:
        return None

    def ingest(
        self, day: int, trusted: dict[int, list[tuple[Claim, bool]]], served: dict[int, list[tuple[Claim, bool]]]
    ) -> dict[int, int]:
        return {}

    def predict(self, collection: int, claims: list[Claim]) -> list[int]:
        return [c.pred for c in claims]

    def alarm(self) -> bool:
        return False


class StubArm(NoLearning):
    stub = True

    def __init__(self, name: str) -> None:
        self.name = name


def best_cut(claims: list[Claim], labels: list[int]) -> tuple[float, float] | None:
    ordered = sorted(set(c.score for c in claims))
    if len(ordered) < 2:
        return None
    best: tuple[float, float] | None = None
    for low, high in itertools.pairwise(ordered):
        cut = (low + high) / 2
        value = balanced_accuracy(labels, [int(c.score >= cut) for c in claims])
        if value is not None and (best is None or value > best[1]):
            best = (cut, value)
    return best


def cross_validated(claims: list[Claim], labels: list[int], folds: int = 5) -> list[int] | None:
    predictions = [0] * len(claims)
    for fold in range(folds):
        train = [i for i in range(len(claims)) if i % folds != fold]
        found = best_cut([claims[i] for i in train], [labels[i] for i in train])
        if found is None:
            return None
        for i in range(len(claims)):
            if i % folds == fold:
                predictions[i] = int(claims[i].score >= found[0])
    return predictions


def sign_test_p(wins: int, losses: int) -> float:
    n = wins + losses
    if n == 0:
        return 1.0
    return math.ldexp(float(sum(math.comb(n, k) for k in range(wins, n + 1))), -n)


def beats_shipped(claims: list[Claim], labels: list[int]) -> bool:
    held = cross_validated(claims, labels)
    if held is None:
        return False
    wins = sum(1 for c, y, h in zip(claims, labels, held, strict=True) if h == y and c.pred != y)
    losses = sum(1 for c, y, h in zip(claims, labels, held, strict=True) if h != y and c.pred == y)
    return wins > losses and sign_test_p(wins, losses) <= SWITCH_P


class ThresholdArm(NoLearning):
    stub = False

    def __init__(self, name: str, truth: bool) -> None:
        self.name = name
        self.truth = truth
        self.seen: dict[int, list[tuple[Claim, int]]] = {}
        self.rule: dict[int, float | None] = {}

    def start(self, collections: list[str]) -> None:
        self.seen = {c: [] for c in range(len(collections))}
        self.rule = {c: None for c in range(len(collections))}

    def ingest(
        self, day: int, trusted: dict[int, list[tuple[Claim, bool]]], served: dict[int, list[tuple[Claim, bool]]]
    ) -> dict[int, int]:
        promotions: dict[int, int] = {}
        source = served if self.truth else trusted
        for c, rows in source.items():
            if not rows:
                continue
            self.seen[c].extend((claim, int(label)) for claim, label in rows)
            claims = [claim for claim, _ in self.seen[c]]
            labels = [label for _, label in self.seen[c]]
            positives = sum(labels)
            if len(labels) < MIN_LABELS or positives < MIN_CLASS or len(labels) - positives < MIN_CLASS:
                continue
            found = best_cut(claims, labels)
            cut = found[0] if found and beats_shipped(claims, labels) else None
            if cut != self.rule[c]:
                self.rule[c] = cut
                promotions[c] = promotions.get(c, 0) + 1
        return promotions

    def predict(self, collection: int, claims: list[Claim]) -> list[int]:
        cut = self.rule.get(collection)
        if cut is None:
            return [c.pred for c in claims]
        return [int(c.score >= cut) for c in claims]


STUBS = ("l1+l3", "l1+l2+l3")
L1_ARMS = ("oracle", "l1", "l1-all", "l1-gated")


def make_arm(name: str, allow_stubs: bool = False, cli: LumenCli | None = None, eta: float | None = None) -> Arm:
    if name == "none":
        return NoLearning()
    if name in L1_ARMS:
        if cli is None:
            raise ValueError(f"arm {name} needs a lumen binary")
        return L1Arm(name, cli, name == "oracle", name == "l1-all", name == "l1-gated", eta)
    if name == "standin":
        return ThresholdArm("standin", False)
    if name in STUBS:
        if not allow_stubs:
            raise ValueError(f"arm {name} is a stub for S5 to S7; pass allow_stubs to run it as the no-learning arm")
        return StubArm(name)
    raise ValueError(f"unknown arm {name}")

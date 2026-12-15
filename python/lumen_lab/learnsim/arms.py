import itertools
from typing import Protocol

from lumen_lab.aggrefact import balanced_accuracy
from lumen_lab.learnsim.data import Claim

MIN_LABELS = 20
MIN_CLASS = 5
MIN_GAIN = 0.01


class Arm(Protocol):
    name: str
    stub: bool

    def start(self, collections: list[str]) -> None: ...

    def observe(self, day: int, arrivals: dict[int, list[Claim]]) -> None: ...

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
            shipped = balanced_accuracy(labels, [claim.pred for claim in claims])
            cut = found[0] if found and shipped is not None and found[1] > shipped + MIN_GAIN else None
            if cut != self.rule[c]:
                self.rule[c] = cut
                promotions[c] = promotions.get(c, 0) + 1
        return promotions

    def predict(self, collection: int, claims: list[Claim]) -> list[int]:
        cut = self.rule.get(collection)
        if cut is None:
            return [c.pred for c in claims]
        return [int(c.score >= cut) for c in claims]


STUBS = ("l1", "l1+l3", "l1+l2+l3")


def make_arm(name: str, allow_stubs: bool = False) -> Arm:
    if name == "none":
        return NoLearning()
    if name == "oracle":
        return ThresholdArm("oracle", True)
    if name == "standin":
        return ThresholdArm("standin", False)
    if name in STUBS:
        if not allow_stubs:
            raise ValueError(f"arm {name} is a stub for S5 to S7; pass allow_stubs to run it as the no-learning arm")
        return StubArm(name)
    raise ValueError(f"unknown arm {name}")

import hashlib
from typing import Any

from lumen_lab.learnsim.cli_runner import LumenCli
from lumen_lab.learnsim.data import Claim

GLOBAL_CUT = 0.5
HOLDOUT_SHARE = 0.3
HOLDOUT_MIN = 100
QUERY_BUDGET = 20


def verdict(score: float, shipped: int, cut: float, global_cut: float = GLOBAL_CUT) -> int:
    if cut > global_cut:
        return int(bool(shipped) and score >= cut)
    return int(bool(shipped) or cut <= score < global_cut)


def holdout_order(index: int, collection: int) -> bytes:
    return hashlib.blake2b(f"holdout:{collection}:{index}".encode(), digest_size=8).digest()


class L1Arm:
    stub = False

    def __init__(
        self,
        name: str,
        cli: LumenCli,
        truth: bool = False,
        all_labels: bool = False,
        gate_tightening: bool = False,
        eta: float | None = None,
    ) -> None:
        self.name = name
        self.cli = cli
        self.truth = truth
        self.all_labels = all_labels or truth
        self.gate_tightening = gate_tightening
        self.eta = eta
        self.alarms: list[tuple[int, int]] = []

    def start(self, collections: list[str]) -> None:
        n = range(len(collections))
        self.labels: dict[int, dict[int, tuple[Claim, int]]] = {c: {} for c in n}
        self.drawn: dict[int, set[int]] = {c: set() for c in n}
        self.seen_scores: dict[int, list[float]] = {c: [] for c in n}
        self.champion: dict[int, dict[str, float]] = {
            c: {"cut": GLOBAL_CUT, "certified": GLOBAL_CUT, "alpha": 1.0, "beta": 0.0} for c in n
        }
        self.holdout: dict[int, set[int]] = {c: set() for c in n}
        self.retired: dict[int, set[int]] = {c: set() for c in n}
        self.queries: dict[int, int] = dict.fromkeys(n, 0)
        self.since: dict[int, int] = dict.fromkeys(n, 0)
        self.reverted: dict[int, float] = dict.fromkeys(n, GLOBAL_CUT)
        self.alarmed = False
        self.alarms = []

    def observe(self, day: int, arrivals: dict[int, list[Claim]]) -> None:
        for c, fresh in arrivals.items():
            self.seen_scores[c].extend(claim.score for claim in fresh)

    def audit(self, drawn: dict[int, set[int]]) -> None:
        for c, indexes in drawn.items():
            self.drawn[c] |= indexes

    def usable(self, c: int) -> list[tuple[Claim, int]]:
        return [row for index, row in self.labels[c].items() if self.all_labels or index in self.drawn[c]]

    def freeze(self, c: int, rows: list[tuple[Claim, int]]) -> None:
        if self.holdout[c]:
            if self.queries[c] < QUERY_BUDGET:
                return
            self.retired[c] |= self.holdout[c]
            self.holdout[c] = set()
            self.queries[c] = 0
        fresh = [claim.index for claim, _ in rows if claim.index not in self.retired[c]]
        if len(fresh) < 2 * HOLDOUT_MIN:
            return
        size = max(HOLDOUT_MIN, -int(-len(fresh) * HOLDOUT_SHARE // 1))
        self.holdout[c] = set(sorted(fresh, key=lambda i: holdout_order(i, c))[:size])

    def payload(self, c: int, rows: list[tuple[Claim, int]], everything: list[list[float]]) -> dict[str, Any]:
        def encode(part: list[tuple[Claim, int]]) -> list[list[float]]:
            return [[claim.score, claim.pred, label] for claim, label in part]

        champion = self.champion[c]
        settings: dict[str, Any] = {
            "global_cut": GLOBAL_CUT,
            "gate_tightening": self.gate_tightening,
            "query_budget": QUERY_BUDGET,
            "seed": c,
        }
        if self.eta is not None:
            settings["eta"] = self.eta
        return {
            "settings": settings,
            "champion": champion,
            "queries_used": self.queries[c],
            "start": self.reverted[c],
            "train": encode([r for r in rows if r[0].index not in self.holdout[c]]),
            "holdout": encode([r for r in rows if r[0].index in self.holdout[c]]),
            "stream": encode(rows[self.since[c] :]),
            "global": everything,
            "unlabelled": self.seen_scores[c],
        }

    def ingest(
        self, day: int, trusted: dict[int, list[tuple[Claim, bool]]], served: dict[int, list[tuple[Claim, bool]]]
    ) -> dict[int, int]:
        source = served if self.truth else trusted
        changed = []
        for c, incoming in source.items():
            for claim, label in incoming:
                if claim.index not in self.labels[c]:
                    self.labels[c][claim.index] = (claim, int(label))
                    changed.append(c)
        self.alarmed = False
        targets = sorted({c for c in changed if self.usable(c)})
        if not targets:
            return {}
        everything = [
            [claim.score, label]
            for c in sorted(self.labels)
            for claim, label in self.usable(c)
            if claim.index not in self.holdout[c]
        ]
        calls = []
        for c in targets:
            rows = self.usable(c)
            self.freeze(c, rows)
            calls.append(self.payload(c, rows, everything))
        results = self.cli.calibrate(calls)
        promotions: dict[int, int] = {}
        for c, out in zip(targets, results, strict=True):
            before = self.champion[c]["cut"]
            self.champion[c] = out["champion"]
            self.queries[c] = out["queries_used"]
            if out["rolled_back"]:
                rows = self.usable(c)
                self.alarmed = True
                self.alarms.append((c, rows[self.since[c] + out["alarm"]][0].index))
                self.since[c] = len(rows)
                self.reverted[c] = out["champion"]["cut"]
            if out["champion"]["cut"] != before:
                promotions[c] = 1
        return promotions

    def predict(self, collection: int, claims: list[Claim]) -> list[int]:
        cut = self.champion[collection]["cut"]
        return [verdict(c.score, c.pred, cut) for c in claims]

    def alarm(self) -> bool:
        return self.alarmed

from typing import Any

import pytest

from lumen_lab.learnsim.arms import make_arm
from lumen_lab.learnsim.cli_runner import LumenCli, find_binary
from lumen_lab.learnsim.data import Claim, Collection
from lumen_lab.learnsim.l1 import L1Arm, verdict
from lumen_lab.learnsim.pipeline import Config, simulate
from lumen_lab.learnsim.s5 import drift_stream


class FakeCli(LumenCli):
    def __init__(self, cuts: list[float], alarm_at: int | None = None) -> None:
        self.cuts = cuts
        self.alarm_at = alarm_at
        self.seen: list[dict[str, Any]] = []
        self.calls = 0

    def calibrate(self, calls: list[dict[str, Any]]) -> list[dict[str, Any]]:
        out = []
        for call in calls:
            self.seen.append(call)
            cut = self.cuts.pop(0) if self.cuts else call["champion"]["cut"]
            rolled = self.alarm_at is not None and len(call["stream"]) > self.alarm_at
            out.append(
                {
                    "champion": {**call["champion"], "cut": cut},
                    "queries_used": 0,
                    "rolled_back": rolled,
                    "alarm": self.alarm_at if rolled else None,
                }
            )
        return out


def claims(n: int) -> list[Claim]:
    return [Claim("a", i, i % 2, 1, 0.9 if i % 2 else 0.6, i) for i in range(n)]


def test_the_shipped_cut_keeps_shipped_verdicts() -> None:
    for score, shipped in [(0.1, 1), (0.9, 0), (0.45, 0), (0.55, 1)]:
        assert verdict(score, shipped, 0.5) == shipped
    assert verdict(0.55, 1, 0.6) == 0
    assert verdict(0.45, 0, 0.4) == 1
    assert verdict(0.9, 0, 0.4) == 0


def test_only_audit_labels_drive_the_l1_arm() -> None:
    cli = FakeCli([0.7])
    arm = L1Arm("l1", cli)
    arm.start(["a"])
    rows = claims(10)
    assert arm.ingest(0, {0: [(c, bool(c.label)) for c in rows]}, {}) == {}
    assert not cli.seen
    arm.audit({0: {1, 3}})
    assert arm.ingest(1, {0: [(c, bool(c.label)) for c in claims(12)]}, {}) == {0: 1}
    assert [row[0] for row in cli.seen[0]["stream"]] == [0.9, 0.9]
    assert arm.predict(0, rows[:2]) == [0, 1]


def test_an_alarm_is_recorded_and_the_stream_restarts() -> None:
    arm = L1Arm("l1-all", FakeCli([0.7, 0.5], alarm_at=3), all_labels=True)
    arm.start(["a"])
    rows = claims(8)
    arm.ingest(0, {0: [(c, bool(c.label)) for c in rows]}, {})
    assert arm.alarm()
    assert arm.alarms == [(0, 3)]
    assert arm.since[0] == 8
    arm.ingest(1, {0: []}, {})
    assert not arm.alarm()


def test_a_spent_holdout_is_retired_into_training_and_redrawn_from_fresh_labels() -> None:
    arm = L1Arm("l1-all", FakeCli([]), all_labels=True)
    arm.start(["a"])
    rows = [(c, c.label) for c in claims(250)]
    arm.freeze(0, rows)
    first = set(arm.holdout[0])
    assert len(first) == 100
    arm.queries[0] = 20
    arm.freeze(0, rows)
    assert arm.holdout[0] == set()
    assert arm.retired[0] == first
    assert arm.queries[0] == 0
    more = rows + [(c, c.label) for c in claims(400)[250:]]
    arm.freeze(0, more)
    assert len(arm.holdout[0]) == 100
    assert not arm.holdout[0] & first
    payload = arm.payload(0, more, [])
    assert len(payload["train"]) == len(more) - 100


def test_drift_stream_renumbers_and_marks_the_switch() -> None:
    a = Collection("x", claims(3), [], claims(2))
    b = Collection("y", claims(2), [], claims(1))
    col, switch = drift_stream([a, b], "x", "y")
    assert switch == 3
    assert [c.index for c in col.stream] == list(range(5))


def test_l1_arms_need_a_binary() -> None:
    with pytest.raises(ValueError, match="needs a lumen binary"):
        make_arm("l1")


def binary() -> str | None:
    try:
        found = find_binary()
        LumenCli(found).calibrate([{"settings": {"global_cut": 0.5}}])
        return found
    except (FileNotFoundError, RuntimeError):
        return None


@pytest.mark.skipif(binary() is None, reason="no lumen binary with `learn calibrate`")
def test_the_l1_arm_runs_against_the_recipe_deterministically() -> None:
    rows = claims(400)
    col = Collection("a", rows, [], rows[:50])
    cli = LumenCli(binary())
    cfg = Config(budget=None, sampler="active+audit", audit_p=0.2)
    trace = simulate([col], cfg, cli)
    cuts = []
    for _ in range(2):
        arm = make_arm("l1-all", cli=cli)
        assert isinstance(arm, L1Arm)
        arm.start(["a"])
        for batch in trace.batches:
            arm.observe(batch.day, batch.arrivals)
            arm.audit(batch.audit)
            arm.ingest(batch.day, batch.trusted, batch.served)
        cuts.append(arm.champion[0]["cut"])
    assert cuts[0] == cuts[1]

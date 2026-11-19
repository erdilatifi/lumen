from typing import Any

from lumen_lab import autolab


def fake(quality: dict[str, float], latency: dict[str, float], calls: list[tuple[str, int]]) -> autolab.Evaluate:
    def evaluate(arm: str, ids: list[str]) -> dict[str, dict[str, Any]]:
        calls.append((arm, len(ids)))
        return {
            i: {"recall_at_budget": quality[arm] + (0.05 if int(i) % 2 else -0.05), "latency_ms": latency[arm]}
            for i in ids
        }

    return evaluate


def test_rungs_end_at_the_full_pool() -> None:
    assert autolab.rungs(300) == [50, 150, 300]
    assert autolab.rungs(120) == [50, 120]
    assert autolab.rungs(40) == [40]


def test_halving_prunes_weak_arms_and_keeps_the_baseline() -> None:
    arms = ["base", "a", "b", "c", "d", "e"]
    quality = {"base": 0.5, "a": 0.7, "b": 0.6, "c": 0.4, "d": 0.3, "e": 0.2}
    latency = dict.fromkeys(arms, 100.0) | {"b": 50.0}
    calls: list[tuple[str, int]] = []
    ids = [str(i) for i in range(200)]
    points = {p.arm: p for p in autolab.halve(arms, "base", ids, fake(quality, latency, calls))}
    assert points["a"].pruned_at is None and points["a"].questions == 200
    assert points["base"].pruned_at is None
    assert points["e"].pruned_at == 50 and points["e"].questions == 50
    assert sum(n for arm, n in calls if arm == "a") == 200
    assert points["a"].winner and not points["base"].winner
    table = autolab.table(list(points.values()))
    assert "pruned at 50" in table
    assert points["e"].comparison is not None and points["e"].comparison.delta.mean < 0


def test_the_baseline_does_not_take_a_survivor_slot() -> None:
    scores = {"base": 0.9, "a": 0.5, "b": 0.4, "c": 0.3}
    assert autolab.survivors(scores, "base") == ["base", "a"]


def test_arms_tied_at_the_cut_line_survive_together() -> None:
    scores = {"base": 0.9, "a": 0.5, "b": 0.4, "c": 0.4, "d": 0.4, "e": 0.3, "f": 0.2}
    assert autolab.survivors(scores, "base") == ["base", "a", "b", "c", "d"]
    assert autolab.survivors({"base": 0.1, "x": 0.2, "y": 0.2, "z": 0.2}, "base") == ["base", "x", "y", "z"]
    assert autolab.survivors({"base": 0.1}, "base") == ["base"]


def test_front_keeps_only_undominated_points() -> None:
    fast = autolab.Point("fast", 10, 0.5, 50.0)
    good = autolab.Point("good", 10, 0.7, 100.0)
    worse = autolab.Point("worse", 10, 0.6, 120.0)
    assert {p.arm for p in autolab.front([fast, good, worse])} == {"fast", "good"}


def test_order_is_seeded_and_independent_of_input_order() -> None:
    ids = [str(i) for i in range(20)]
    assert autolab.order(ids) == autolab.order(list(reversed(ids)))
    assert autolab.order(ids, 1) != autolab.order(ids, 2)

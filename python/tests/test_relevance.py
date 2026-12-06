from typing import Any

from lumen_lab import relevance


def row(case: str, correct: bool, answered: bool = True, answerable: bool = True) -> dict[str, Any]:
    return {
        "case_id": case,
        "set": "s",
        "answerable": answerable,
        "answered": answered,
        "correct": correct,
        "wrong": answered and not correct,
        "reason": "answered" if answered else "low_support",
        "false_abstain": (not answered) if answerable else None,
    }


BASE = [row("a", True), row("b", True), row("c", False), row("d", False, answerable=False), row("e", False, False)]


def scored(values: dict[str, float]) -> list[dict[str, Any]]:
    return [{"case_id": k, "relevance": v} for k, v in values.items()]


def test_the_gate_withdraws_answers_below_the_threshold_only() -> None:
    rows = relevance.gated(BASE, {"a": 0.9, "b": 0.2, "c": 0.01, "d": 0.03, "e": None}, 0.1)
    by_id = {r["case_id"]: r for r in rows}
    assert by_id["a"]["answered"] and by_id["b"]["answered"]
    assert not by_id["c"]["answered"] and by_id["c"]["reason"] == "off_topic" and by_id["c"]["false_abstain"]
    assert not by_id["d"]["answered"] and by_id["d"]["false_abstain"] is None
    assert by_id["e"]["reason"] == "low_support"


def test_the_fitted_threshold_keeps_every_correct_answer() -> None:
    score = {"a": 0.42, "b": 0.073, "c": 0.01, "d": 0.03}
    threshold = relevance.fit(BASE, score)
    assert threshold == 0.07
    rows = relevance.gated(BASE, score, threshold)
    assert sum(r["correct"] for r in rows) == 2
    assert sum(r["wrong"] for r in rows) == 0


def test_gate_quality_counts_withdrawn_answers_by_correctness() -> None:
    quality = relevance.gate_quality(BASE, {"a": 0.9, "b": 0.02, "c": 0.01, "d": 0.5}, 0.05)
    assert quality["answers"] == 4 and quality["wrong"] == 2
    assert quality["withdrawn_wrong"] == 1 and quality["withdrawn_right"] == 1
    assert quality["accuracy"] == 0.5


def test_a_candidate_that_loses_correct_answers_is_reported_worse() -> None:
    many = [row(f"q{i}", True) for i in range(40)]
    base_arm, _ = relevance.arm("base", many, scored({f"q{i}": 0.9 for i in range(40)}), 0.05)
    worse_arm, _ = relevance.arm("worse", many, scored({f"q{i}": 0.01 for i in range(40)}), 0.05)
    same_arm, _ = relevance.arm("same", many, scored({f"q{i}": 0.8 for i in range(40)}), 0.05)
    paired = relevance.compare(base_arm, [worse_arm, same_arm], ["s"])
    assert relevance.verdicts(paired) == {"worse": "significantly worse", "same": "no significant loss"}

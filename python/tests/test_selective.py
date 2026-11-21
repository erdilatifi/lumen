import math
from typing import Any

from lumen_lab import selective
from lumen_lab.selective import Outcome


def out(case: str, conf: float, label: str | None = "correct", answerable: bool = True, answer: str = "x") -> Outcome:
    return Outcome(case, conf, True, True, answerable, label, answer)


def test_wrong_counts_unanswerable_and_incorrect_and_harsh_partial() -> None:
    assert out("a", 0.9, "incorrect").wrong()
    assert out("a", 0.9, None, answerable=False).wrong()
    assert not out("a", 0.9, "partial").wrong()
    assert out("a", 0.9, "partial").wrong(harsh=True)
    assert not Outcome("a", 0.9, False, False, True, None, "").wrong()


def test_curve_groups_ties_and_accumulates() -> None:
    items = [out("a", 0.9), out("b", 0.9, "incorrect"), out("c", 0.5), Outcome("d", 0.0, False, False, True, None, "")]
    points = selective.curve(items)
    assert [(p.threshold, p.shown, p.wrong, p.covered) for p in points] == [(0.9, 2, 1, 2), (0.5, 3, 1, 3)]
    assert selective.total(items) == 4


def test_coverage_at_respects_floor_and_risk() -> None:
    right = [out(f"r{i}", 1 - i / 100) for i in range(20)]
    wrong = [out(f"w{i}", 0.5 - i / 100, "incorrect") for i in range(5)]
    points = selective.curve(right + wrong)
    assert selective.coverage_at(points, 25, 0.05) == 21 / 25
    assert selective.coverage_at(points, 25, 0.0) == 20 / 25
    few = selective.curve(right[:5])
    assert selective.coverage_at(few, 5, 0.05) == 0.0
    assert math.isnan(selective.coverage_at(points, 0, 0.05))


def test_area_is_zero_without_errors_and_positive_with_them() -> None:
    clean = [out(f"r{i}", 1 - i / 100) for i in range(10)]
    assert selective.area(selective.curve(clean), 10) == 0.0
    mixed = [*clean, out("w", 0.01, "incorrect")]
    assert selective.area(selective.curve(mixed), 11) > 0


def test_bootstrap_intervals_contain_the_point() -> None:
    items = [out(f"r{i}", 1 - i / 100) for i in range(30)] + [out("w", 0.2, "incorrect")]
    for e in selective.bootstrap(items, harsh=False):
        assert e.n == len(items)
        assert e.low <= e.mean <= e.high or math.isnan(e.low)


def test_outcomes_drops_relabelled_and_unjudged() -> None:
    cases: dict[str, dict[str, Any]] = {
        "a": {"gold_spans": [1]},
        "b": {"gold_spans": []},
        "c": {"gold_spans": [1]},
        "d": {"gold_spans": [1]},
    }
    rows = {
        "a": {"answer": "x", "abstained": False, "confidence": 0.8, "judge": {"verdict": "correct"}},
        "b": {"answer": "x", "abstained": False, "confidence": 0.7},
        "c": {"answer": "x", "abstained": False, "confidence": 0.6},
        "d": {"answer": "", "abstained": True, "confidence": 0.0, "abstain_reason": "no_evidence"},
        "z": {"answer": "x", "abstained": False},
    }
    items, dropped = selective.outcomes(rows, cases, ["b"])
    assert [o.case_id for o in items] == ["a", "d"]
    assert items[0].shown and items[0].label == "correct"
    assert not items[1].candidate
    assert dropped == {"labelled unanswerable, audited answerable": 1, "answer without a verdict": 1}


def test_human_outcomes_uses_audited_labels() -> None:
    key = {
        "runs": [{"run": "r", "eval_set": "e"}],
        "items": [
            {"item": "A1", "run": "r", "case_id": "a", "eval_set": "e", "labelled_answerable": True},
            {"item": "A2", "run": "r", "case_id": "b", "eval_set": "e", "labelled_answerable": True},
        ],
        "outcomes": {
            "r": {
                "a": {"outcome": "shown", "answerable": True},
                "b": {"outcome": "shown", "answerable": True},
                "c": {"outcome": "held", "answerable": False},
                "d": {"outcome": "error", "answerable": True},
            }
        },
    }
    labels = {"A1": {"correct": "correct", "supported": "yes"}, "A2": {"correct": "wrong", "supported": "no"}}
    rows = {k: {"confidence": c} for k, c in {"a": 0.9, "b": 0.8, "c": 0.1, "d": 0.5}.items()}
    items = selective.human_outcomes(key, labels, "r", rows)
    assert [(o.case_id, o.candidate, o.label) for o in items] == [
        ("a", True, "correct"),
        ("b", True, "incorrect"),
        ("c", False, None),
    ]


def test_gates_match_the_preregistered_patterns() -> None:
    assert selective.gated(out("a", 0.9, answer="The documentation does not say."), ("G1",))
    assert selective.gated(out("a", 0.9, answer="Use a Mutex (or an RwLock)."), ("G2",))
    assert not selective.gated(out("a", 0.9, answer="Use a Mutex."), ("G1", "G2"))


def test_gate_rule_adopts_only_when_it_removes_more_wrong_than_right() -> None:
    right = [out(f"r{i}", 0.9) for i in range(200)]
    wrong = [out(f"w{i}", 0.9, "incorrect", answer="The docs do not mention it.") for i in range(3)]
    result = selective.gate(right + wrong, ("G1",))
    assert (result.removed_wrong, result.removed_right) == (3, 0)
    assert result.rule == "passes"
    assert result.after.wrong == 0 and result.delta.mean < 0
    costly = right + [out("x", 0.9, answer="The docs do not mention it.") for _ in range(4)]
    assert selective.gate(costly, ("G1",)).rule == "fails"
    assert selective.gate(right, ("G1",)).rule == "silent"


def test_holm_family_and_report_lines() -> None:
    items = [out(f"r{i}", 0.9) for i in range(50)] + [out("w", 0.9, "incorrect", answer="Use A (or B).")]
    results = selective.family(items)
    assert [r.gates for r in results] == [("G1",), ("G2",), tuple(selective.GATES)]
    adjusted = selective.holm_family(results)
    assert len(adjusted) == 4
    assert any("passes" in line for line in selective.gate_rows("x", results, adjusted))
    assert selective.curve_section("x", items, "model-judged")[0] == "### x"
    assert len(selective.removed_examples(items, str)) == 4

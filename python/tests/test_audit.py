import json
from typing import Any

import pytest

from lumen_lab import audit

SOURCE = {"tag": "S1", "document_id": "d", "start": 0, "end": 4, "text": "text", "score": 0.5}
ROW = {"generator": "g", "confidence": 0.8, "verdicts": ["supported"]}


def hit(sources: list[dict[str, Any]], confidence: float = 0.8, generator: str = "g") -> tuple[Any, ...]:
    return json.dumps(sources), confidence, generator, json.dumps([{"verdict": "supported"}])


def test_citations_keep_the_one_matching_trace() -> None:
    other = {**SOURCE, "text": "else"}
    found = audit.citations([hit([SOURCE]), hit([other], confidence=0.1), hit([other], generator="h")], ROW)
    assert found == [{k: SOURCE[k] for k in ("tag", "document_id", "start", "end", "text")}]


def test_citations_refuse_none_or_several_traces() -> None:
    with pytest.raises(audit.Invalid, match="0 stored"):
        audit.citations([hit([SOURCE], generator="h")], ROW)
    with pytest.raises(audit.Invalid, match="2 stored"):
        audit.citations([hit([SOURCE]), hit([{**SOURCE, "text": "else"}])], ROW)


def test_cited_only_keeps_tags_in_the_answer() -> None:
    sources = [{"tag": "S1"}, {"tag": "S2"}, {"tag": "S10"}]
    assert audit.cited_only("A [S1]. B [S10].", sources) == [{"tag": "S1"}, {"tag": "S10"}]


def test_fence_is_longer_than_any_backtick_run() -> None:
    assert audit.fence("a ```` b").startswith("`````text\n")
    assert audit.fence("plain").startswith("```text\n")


def test_numbering_is_a_seeded_permutation() -> None:
    records = [{"case_id": str(i)} for i in range(20)]
    first = audit.number(records, "A", 1)
    assert [r["item"] for r in first] == [f"A{i:03d}" for i in range(1, 21)]
    assert sorted(r["case_id"] for r in first) == sorted(r["case_id"] for r in records)
    assert first == audit.number(records, "A", 1)
    assert first != audit.number(records, "A", 2)


def test_sheet_hides_the_key() -> None:
    item = {
        "item": "A001",
        "question": "q?",
        "reference": None,
        "gold": [],
        "answer": "a [S1].",
        "sources": [{"tag": "S1", "path": "p.md", "text": "t"}],
        "run": "secret-run",
        "judge": "wrong",
    }
    text = audit.sheet("T", "pins", [item])
    assert "## A001" in text and "no reference" in text and "[S1] `p.md`" in text
    assert "secret-run" not in text and "wrong" not in text.split("## A001")[1]


def labels(rows: list[tuple[str, str, str]]) -> str:
    return "item,correct,supported,note\n" + "".join(f"{i},{c},{s},\n" for i, c, s in rows)


def test_read_labels_validates() -> None:
    good = audit.read_labels(labels([("A1", "Correct", "yes"), ("A2", "wrong", "no")]), ["A1", "A2"])
    assert good["A1"] == {"correct": "correct", "supported": "yes", "note": ""}
    with pytest.raises(audit.Invalid) as e:
        audit.read_labels(labels([("A1", "fine", "yes"), ("A1", "wrong", "no"), ("A9", "wrong", "no")]), ["A1", "A2"])
    message = str(e.value)
    assert "correct='fine'" in message and "labelled twice" in message and "1 items unlabelled" in message
    assert "unknown items A9" in message


def test_template_round_trips_through_read_labels() -> None:
    text = audit.template(["A1"]).replace("A1,,,", "A1,partial,partly,")
    assert audit.read_labels(text, ["A1"])["A1"]["correct"] == "partial"


def test_agreement_is_perfect_on_identical_labels() -> None:
    values = ["correct"] * 8 + ["wrong"] * 2 + ["partial"] * 2
    found = audit.agree(values, values, audit.CORRECT)
    assert found.three.mean == pytest.approx(1.0)
    assert found.two.mean == pytest.approx(1.0)
    assert (found.agreed, found.n) == (12, 12)


def test_stricter_orders_labels() -> None:
    assert audit.stricter("correct", "correct", "partial") == "partial"
    assert audit.stricter("correct", "wrong", "partial") == "wrong"
    assert audit.stricter("supported", "yes", "no") == "no"


def raters() -> tuple[dict[str, dict[str, str]], dict[str, dict[str, str]]]:
    r1 = {"A1": {"correct": "correct", "supported": "yes"}, "A2": {"correct": "partial", "supported": "yes"}}
    r2 = {"A1": {"correct": "correct", "supported": "yes"}, "A2": {"correct": "wrong", "supported": "partly"}}
    return r1, r2


def test_disagreements_list_each_field() -> None:
    found = audit.disagreements(*raters())
    assert [(d["item"], d["field"], d["r1"], d["r2"]) for d in found] == [
        ("A2", "correct", "partial", "wrong"),
        ("A2", "supported", "yes", "partly"),
    ]


def test_merge_applies_decisions_and_lists_unresolved() -> None:
    decisions = [
        {"item": "A2", "field": "correct", "label": "wrong", "decided_by": "stricter", "reason": "no third person"},
        {"item": "A2", "field": "supported", "label": "yes", "decided_by": "discussion", "reason": "line 4 says so"},
    ]
    merged, unresolved = audit.merge(*raters(), decisions)
    assert merged["A2"] == {"correct": "wrong", "supported": "yes"}
    assert merged["A1"] == {"correct": "correct", "supported": "yes"}
    assert unresolved == [("A2", "correct")]


def test_merge_refuses_missing_or_lenient_decisions() -> None:
    lenient = [{"item": "A2", "field": "correct", "label": "partial", "decided_by": "stricter", "reason": "r"}]
    with pytest.raises(audit.Invalid, match="stricter label is wrong"):
        audit.merge(*raters(), lenient)
    with pytest.raises(audit.Invalid, match="A2 supported"):
        audit.merge(*raters(), [{**lenient[0], "label": "wrong"}])
    unreasoned = [{"item": "A2", "field": "correct", "label": "wrong", "decided_by": "third", "reason": " "}]
    with pytest.raises(audit.Invalid, match="A2 correct"):
        audit.merge(*raters(), unreasoned)


def test_holm_matches_the_step_down_procedure() -> None:
    assert audit.holm([0.01, 0.04, 0.03, 0.005]) == pytest.approx([0.03, 0.06, 0.06, 0.02])
    assert audit.holm([0.5, 0.9]) == pytest.approx([1.0, 1.0])


def test_harsh_turns_partial_into_wrong() -> None:
    assert audit.harsh({"A": {"correct": "partial", "supported": "yes"}})["A"]["correct"] == "wrong"


def toy_key() -> tuple[dict[str, Any], dict[str, dict[str, str]]]:
    runs = [
        {"collection": "c", "eval_set": "s", "run": "new", "version": "m23", "generators": {"g": 3}},
        {"collection": "c", "eval_set": "s", "run": "old", "version": "v1", "generators": {"g": 2}},
    ]
    outcomes = {
        "new": {
            "a": {"answerable": True, "outcome": "shown"},
            "b": {"answerable": True, "outcome": "shown"},
            "c": {"answerable": False, "outcome": "shown"},
            "d": {"answerable": True, "outcome": "held"},
            "e": {"answerable": True, "outcome": "error"},
        },
        "old": {
            "a": {"answerable": True, "outcome": "shown"},
            "b": {"answerable": True, "outcome": "held"},
            "c": {"answerable": False, "outcome": "held"},
            "d": {"answerable": True, "outcome": "shown"},
            "e": {"answerable": True, "outcome": "shown"},
        },
    }
    shown = [("new", "a"), ("new", "b"), ("new", "c"), ("old", "a"), ("old", "d"), ("old", "e")]
    items = [
        {"item": f"A{k}", "eval_set": "s", "run": r, "case_id": c, "judge": "correct", "assistant": None}
        for k, (r, c) in enumerate(shown)
    ]
    verdicts = ["correct", "wrong", "partial", "wrong", "correct", "correct"]
    labels = {f"A{k}": {"correct": v, "supported": "yes"} for k, v in enumerate(verdicts)}
    return {"runs": runs, "outcomes": outcomes, "items": items}, labels


def test_run_result_counts_relabelled_questions_as_answerable() -> None:
    key, labels = toy_key()
    found = audit.run_result(key, labels, key["runs"][0])
    assert (found.shown, found.correct, found.partial, found.wrong) == (3, 1, 1, 1)
    assert (found.shown_answerable, found.answerable) == (3, 4)
    assert found.supported == {"yes": 3, "partly": 0, "no": 0}


def test_pairs_use_cases_both_runs_returned_without_error() -> None:
    key, labels = toy_key()
    good, wrong = audit.pairs(key, labels)
    assert good.shared == 4
    assert (good.gains, good.losses) == (2, 1)
    assert (wrong.gains, wrong.losses) == (1, 1)


def test_report_states_label_type_and_variant() -> None:
    key, labels = toy_key()
    manifest = {
        "created": "2026-11-20",
        "git_sha": "abc",
        "git_dirty": False,
        "seeds": [1, 2],
        "eval_sets": {"s": {"split": "s-g1", "tiers": {"dev": 3}}},
        "runs": key["runs"],
        "judge": "judge-model",
    }
    text = audit.report("audit", manifest, key, labels, labels, [], {"date": "2026-11-21", "sha": "def"})
    assert "**human-labelled**" in text
    assert "Sensitivity: partial counted as wrong" in text
    assert "1/3 = 33.3%" in text
    assert "unreliable" not in text

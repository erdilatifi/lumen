import json
import sqlite3
from typing import Any

import pytest

from lumen_lab import audit, spanaudit

TEXT = "alpha beta gamma delta epsilon"


def case(i: int, kind: str = "factual", **over: Any) -> dict[str, Any]:
    return {
        "id": f"c{i:03d}",
        "question": f"what is {i}?",
        "gold_spans": [{"document_id": "d1", "start": 6, "end": 10, "revision": "r"}],
        "anchors": [{"text": "beta", "prefix": "", "suffix": "", "content_hash": "h"}],
        "kind": kind,
        "split": "dev",
        "stale": False,
        "review": "accepted",
        "collection": "docs",
        **over,
    }


def db() -> sqlite3.Connection:
    conn = sqlite3.connect(":memory:")
    conn.executescript(
        "create table collections (id text, name text);"
        "create table eval_sets (id text, collection_id text, name text);"
        "create table eval_cases (id text, eval_set_id text, question text, gold_spans text, anchors text, "
        "kind text, split text, stale integer, review text);"
        "create table documents (id text, uri text, text text);"
        "insert into collections values ('k', 'docs');"
        "insert into eval_sets values ('s', 'k', 'set-a'), ('t', 'k', 'set-b');"
    )
    c = case(1)
    conn.execute(
        "insert into eval_cases values (?, 's', ?, ?, ?, ?, ?, 0, ?)",
        (c["id"], c["question"], json.dumps(c["gold_spans"]), json.dumps(c["anchors"]), "factual", "dev", "accepted"),
    )
    conn.execute("insert into eval_cases values ('c900', 't', 'q', '[]', '[]', 'factual', 'dev', 1, null)")
    conn.execute("insert into documents values ('d1', 'book/ch1.md', ?)", (TEXT,))
    return conn


def test_load_cases_reads_one_set_with_parsed_spans() -> None:
    cases = spanaudit.load_cases(db(), "set-a")
    assert [c["id"] for c in cases] == ["c001"]
    assert cases[0]["gold_spans"][0]["end"] == 10
    assert cases[0]["collection"] == "docs"
    assert cases[0]["stale"] is False


def test_documents_returns_path_and_text_and_refuses_missing() -> None:
    assert spanaudit.documents(db(), {"d1"}) == {"d1": ("book/ch1.md", TEXT)}
    with pytest.raises(spanaudit.Invalid, match="gone"):
        spanaudit.documents(db(), {"d9"})


def test_eligible_keeps_answerable_live_cases_in_scope() -> None:
    cases = [
        case(1),
        case(2, gold_spans=[]),
        case(3, stale=True),
        case(4, review="rejected"),
        case(5, split="test"),
        case(6, split="test"),
        case(7, split="train"),
    ]
    by_split = spanaudit.eligible(cases, spanaudit.Population("x", splits=("train", "dev")))
    assert [c["id"] for c in by_split] == ["c001", "c007"]
    by_tier = spanaudit.eligible(cases, spanaudit.Population("x", tier_split="g"), {"c006", "c003"})
    assert [c["id"] for c in by_tier] == ["c006"]


@pytest.mark.parametrize(
    ("counts", "expected"),
    [
        ({"factual": 30, "multi_hop": 8, "paraphrased": 24}, {"factual": 24, "multi_hop": 7, "paraphrased": 19}),
        ({"factual": 83, "multi_hop": 50, "paraphrased": 66}, {"factual": 21, "multi_hop": 12, "paraphrased": 17}),
        ({"factual": 219}, {"factual": 50}),
        ({"factual": 3, "multi_hop": 1}, {"factual": 3, "multi_hop": 1}),
    ],
)
def test_allocate_is_proportional_by_largest_remainder(counts: dict[str, int], expected: dict[str, int]) -> None:
    assert spanaudit.allocate(counts, 50) == expected


def pools() -> dict[str, list[dict[str, Any]]]:
    return {
        "set-a": [case(i) for i in range(40)],
        "set-b": [case(100 + i, "factual") for i in range(30)] + [case(200 + i, "multi_hop") for i in range(10)],
    }


def test_draw_is_seeded_stratified_and_keeps_practice_apart() -> None:
    chosen, practice, summary = spanaudit.draw(pools(), per_set=8, practice=3)
    again = spanaudit.draw(pools(), per_set=8, practice=3)
    assert (chosen, practice) == again[:2]
    assert summary["set-b"] == {
        "population": {"factual": 30, "multi_hop": 10},
        "sample": {"factual": 6, "multi_hop": 2},
    }
    assert sum(c["eval_set"] == "set-a" for c in chosen) == 8
    assert sum(c["kind"] == "multi_hop" for c in chosen) == 2
    assert len(practice) == 3
    assert not {c["id"] for c in practice} & {c["id"] for c in chosen}


def test_spans_mark_the_span_in_context_and_refuse_drifted_anchors() -> None:
    docs = {"d1": ("book/ch1.md", TEXT)}
    [span] = spanaudit.spans(case(1), docs)
    assert span == {"path": "book/ch1.md", "text": "beta", "before": "alpha ", "after": " gamma delta epsilon"}
    drifted = case(1, anchors=[{"text": "gamma", "prefix": "", "suffix": "", "content_hash": "h"}])
    with pytest.raises(spanaudit.Invalid, match="c001"):
        spanaudit.spans(drifted, docs)


def items() -> list[dict[str, Any]]:
    docs = {"d1": ("book/ch1.md", TEXT)}
    return [
        spanaudit.record({**case(i, "factual" if i % 2 else "paraphrased"), "eval_set": "set-a"}, docs)
        for i in range(6)
    ]


def test_sheets_hide_the_key_and_the_key_holds_it() -> None:
    files = spanaudit.sheets(items(), items()[:2], "Corpus pinned at r.")
    assert set(files) == {
        "sheet-r1.md",
        "sheet-r2.md",
        "labels-r1.csv",
        "labels-r2.csv",
        "practice.md",
        "practice-labels.csv",
        "key.json",
    }
    sheet = files["sheet-r1.md"]
    assert "⟦beta⟧" in sheet
    assert "Corpus pinned at r." in sheet
    for hidden in ("set-a", "paraphrased", "accepted", "c001"):
        assert hidden not in sheet
    key = json.loads(files["key.json"])
    assert {i["case_id"] for i in key["items"]} == {f"c{i:03d}" for i in range(6)}
    assert set(key["items"][0]) == set(spanaudit.KEY_FIELDS)
    assert [i["item"][0] for i in key["practice"]] == ["P", "P"]


def test_reviewers_get_the_same_items_in_different_orders() -> None:
    files = spanaudit.sheets(items(), [], "")
    r1 = [line.split(",")[0] for line in files["labels-r1.csv"].splitlines()[1:]]
    r2 = [line.split(",")[0] for line in files["labels-r2.csv"].splitlines()[1:]]
    assert sorted(r1) == sorted(r2)
    assert r1 != r2


def filled(template: str, contains: str, ambiguous: str) -> str:
    head, *rows = template.splitlines()
    return "\n".join([head, *(f"{r.split(',')[0]},{contains},{ambiguous}," for r in rows)]) + "\n"


def test_template_round_trips_through_read_labels() -> None:
    files = spanaudit.sheets(items(), [], "")
    ids = [i["item"] for i in json.loads(files["key.json"])["items"]]
    labels = audit.read_labels(filled(files["labels-r1.csv"], "partly", "possibly"), ids, spanaudit.FIELDS)
    assert {v["contains"] for v in labels.values()} == {"partly"}
    with pytest.raises(audit.Invalid):
        audit.read_labels(filled(files["labels-r1.csv"], "partial", "no"), ids, spanaudit.FIELDS)


def test_weak_rule_uses_point_estimates() -> None:
    assert not spanaudit.Rates(10, 9, 10, 1, 2).weak
    assert spanaudit.Rates(10, 8, 10, 0, 0).weak
    assert spanaudit.Rates(10, 10, 10, 2, 2).weak


def test_rates_count_the_sensitivity_variant() -> None:
    labels = [
        {"contains": "yes", "ambiguous": "no"},
        {"contains": "partly", "ambiguous": "possibly"},
        {"contains": "no", "ambiguous": "yes"},
    ]
    assert spanaudit.rates(labels) == spanaudit.Rates(3, 1, 2, 1, 2)


def study() -> tuple[dict[str, Any], dict[str, Any], dict[str, dict[str, str]], dict[str, dict[str, str]]]:
    key = {
        "items": [
            {
                "item": f"S{i:02d}",
                "eval_set": "set-a" if i < 12 else "set-b",
                "kind": "factual" if i % 3 else "multi_hop",
            }
            for i in range(24)
        ]
    }
    manifest = {
        "created": "2026-11-20",
        "git_sha": "abc",
        "git_dirty": False,
        "seed": 7,
        "eval_sets": {"set-a": {"population": {"factual": 20}, "sample": {"factual": 12}}},
    }
    r1 = {it["item"]: {"contains": "yes", "ambiguous": "no", "note": ""} for it in key["items"]}
    r2 = {k: dict(v) for k, v in r1.items()}
    r1["S00"]["contains"] = "no"
    r2["S01"]["ambiguous"] = "yes"
    return key, manifest, r1, r2


DECISIONS = [
    {"item": "S00", "field": "contains", "label": "partly", "decided_by": "self", "reason": "re-read"},
    {"item": "S01", "field": "ambiguous", "label": "yes", "decided_by": "stricter", "reason": "no agreement"},
]
PROVENANCE = {"date": "2026-11-27", "sha": "def"}


def test_report_states_rates_agreement_and_unresolved_items() -> None:
    key, manifest, r1, r2 = study()
    text = spanaudit.report("Span validation", manifest, key, r1, r2, DECISIONS, PROVENANCE)
    assert "Label type: **human-labelled**. Two reviewers" in text
    assert "## Reviewer agreement" in text
    assert "unresolved (stricter label kept): 1 (S01 ambiguous)" in text
    assert "| set-a | all | 11/12" in text
    assert "| set-b | all | 12/12" in text
    assert "(n < 10, not interpreted)" in text


def test_report_for_one_labeller_calls_kappa_self_agreement() -> None:
    key, manifest, r1, r2 = study()
    text = spanaudit.report("Span validation", manifest, key, r1, r2, DECISIONS, PROVENANCE, one_labeller=True)
    assert "one labeller, self-agreement" in text
    assert "## Self-agreement between the two passes" in text
    assert "Two reviewers" not in text


def test_report_refuses_missing_adjudication() -> None:
    key, manifest, r1, r2 = study()
    with pytest.raises(audit.Invalid, match="S01 ambiguous"):
        spanaudit.report("Span validation", manifest, key, r1, r2, DECISIONS[:1], PROVENANCE)

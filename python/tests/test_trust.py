from lumen_lab import holdout
from lumen_lab.trust import complete, summary


def test_answerable_cases_keep_the_document_split() -> None:
    assert holdout.split({"id": "a", "gold_spans": [{}], "split": "test"}) == holdout.HELD_OUT
    assert holdout.split({"id": "a", "gold_spans": [{}], "split": "dev"}) == holdout.DEV
    assert holdout.split({"id": "a", "gold_spans": [{}], "split": "train"}) == holdout.DEV


def test_unanswerable_cases_split_by_id_and_stay_put() -> None:
    cases = [{"id": f"case-{i}", "gold_spans": [], "split": "test"} for i in range(200)]
    first = [holdout.split(c) for c in cases]
    assert first == [holdout.split(c) for c in cases]
    assert 60 < first.count(holdout.DEV) < 140


def test_complete_sentences() -> None:
    assert complete("Ownership moves the value. [S1]")
    assert complete("`fn call_tool(&self, request: CallToolRequestParam)` [S2]")
    assert complete("He said “done.”")
    assert not complete("and then the")
    assert not complete("an `unclosed tick.")
    assert not complete("``")


def test_summary_counts_false_abstains_and_gold() -> None:
    rows = [
        {"answerable": True, "reason": "answered", "cites_gold": True, "broken": False, "timings": {"total_ms": 10}},
        {
            "answerable": True,
            "reason": "no_evidence",
            "cites_gold": False,
            "broken": False,
            "timings": {"total_ms": 30},
        },
        {"answerable": False, "reason": "answered", "cites_gold": False, "broken": False, "timings": {}},
    ]
    s = summary(rows)
    assert s["false_abstain"] == 0.5
    assert s["cites_gold"] == 1.0
    assert s["unanswerable_answered"] == 1
    assert s["total_ms_p50"] == 20

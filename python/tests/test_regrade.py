from lumen_lab import regrade


def claim(start: int, end: int, verdict: str) -> dict[str, object]:
    return {"start": start, "end": end, "verdict": verdict}


def test_shown_text_keeps_only_supported_sentences_and_their_layout() -> None:
    answer = "One is here. Two is not.\n\nThree is here."
    checked = [claim(0, 12, "supported"), claim(13, 24, "unsupported"), claim(26, 40, "supported")]
    assert regrade.shown_text(answer, checked) == "One is here.\n\nThree is here."


def test_shown_text_joins_sentences_on_one_line_with_a_space() -> None:
    answer = "A is so. B is not. C is so."
    checked = [claim(19, 27, "supported"), claim(0, 8, "supported"), claim(9, 18, "partial")]
    assert regrade.shown_text(answer, checked) == "A is so. C is so."


def test_only_shown_rows_with_a_dropped_sentence_differ() -> None:
    base = {"error": None, "abstained": False}
    assert regrade.differs(base | {"verdicts": ["supported", "unsupported"]})
    assert regrade.differs(base | {"verdicts": ["partial", "supported"]})
    assert not regrade.differs(base | {"verdicts": ["supported", "supported"]})
    assert not regrade.differs(base | {"verdicts": ["unsupported"]})
    assert not regrade.differs(base | {"abstained": True, "verdicts": ["supported", "unsupported"]})
    assert not regrade.differs(base | {"error": "x", "verdicts": ["supported", "unsupported"]})
    assert not regrade.differs(base | {"shown": "a", "verdicts": ["supported", "unsupported"]})


def test_report_counts_regraded_and_blocked_rows() -> None:
    records = [
        {"run": "r", "case_id": "abcdef0123", "draft_verdict": "correct", "shown_verdict": "partial", "dropped": 1},
        {"run": "r", "case_id": "bbcdef0123", "draft_verdict": "correct", "shown_verdict": "correct", "dropped": 2},
    ]
    text = regrade.report(["r"], records, {"r": 3}, {"r": 5}, "groq/m", ["- Date: x"])
    assert "| r | 5 | 2 | 3 |" in text
    assert "Changed verdicts: 1 of 2." in text
    assert "| r | `abcdef0123` | correct | partial | 1 |" in text

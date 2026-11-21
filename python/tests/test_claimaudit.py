import json
import math
import sqlite3
from pathlib import Path

import pytest

from lumen_lab import audit, claimaudit


def checked(*verdicts: str) -> list[dict[str, object]]:
    return [
        {"sentence_index": i, "sentence": f"Claim {i} [S1] .", "verdict": v, "cited": ["S1"]}
        for i, v in enumerate(verdicts)
    ]


SOURCES = [{"tag": "S1", "document_id": "d1", "start": 4, "end": 9, "text": "lifetimes"}]


def row(case: str, answer: str, verdicts: list[str], **extra: object) -> dict[str, object]:
    return {"case_id": case, "answer": answer, "generator": "mock", "confidence": 0.5, "verdicts": verdicts, **extra}


def test_clean_strips_tags_and_space_before_punctuation() -> None:
    assert claimaudit.clean("Lifetimes bound refs [S1] [S2] .") == "Lifetimes bound refs."


def test_candidates_keep_dev_answers_that_were_not_refused() -> None:
    rows = [
        row("a", "x", []),
        row("b", "x", []),
        row("a", " ", []),
        row("a", "x", [], error="boom"),
        row("a", "x", [], abstain_reason="no_evidence"),
        row("a", "x", [], abstain_reason="unsupported_answer"),
    ]
    kept = list(claimaudit.candidates(rows, {"a"}))
    assert len(kept) == 2


def test_trace_needs_exactly_one_match() -> None:
    claims = json.dumps(checked("supported"))
    hit = (json.dumps(SOURCES), 0.5, "mock", claims)
    sources, found = claimaudit.trace([hit, hit], row("a", "x", ["supported"]))
    assert sources == SOURCES and found[0]["verdict"] == "supported"
    with pytest.raises(audit.Invalid):
        claimaudit.trace([hit], row("a", "x", ["unsupported"]))
    with pytest.raises(audit.Invalid):
        claimaudit.trace([hit, (json.dumps([]), 0.5, "mock", claims)], row("a", "x", ["supported"]))


def test_collect_reads_traces_and_dedupes(tmp_path: Path) -> None:
    db = sqlite3.connect(":memory:")
    db.execute(
        "create table traces (query text, answer text, sources text, confidence real, generator text, claims text)"
    )
    db.execute("create table documents (id text, uri text)")
    db.execute("insert into documents values ('d1', 'book/ch10.md')")
    claims = checked("supported", "partial")
    claims.append({"sentence_index": 2, "sentence": "Uncited.", "verdict": "unsupported", "cited": ["S9"]})
    db.execute(
        "insert into traces values (?, ?, ?, ?, ?, ?)",
        ("q?", "ans", json.dumps(SOURCES), 0.5, "mock", json.dumps(claims)),
    )
    verdicts = ["supported", "partial", "unsupported"]
    for name in ("r-1", "r-2"):
        (tmp_path / f"{name}.jsonl").write_text(json.dumps(row("a", "ans", verdicts)) + "\n", encoding="utf-8")
    (tmp_path / "r-3.jsonl").write_text(json.dumps(row("a", "other", ["supported"])) + "\n", encoding="utf-8")
    records, skipped = claimaudit.collect(db, sorted(tmp_path.glob("*.jsonl")), {"a": "q?"}, {"a"})
    assert [(r["run"], r["verdict"], r["sentence"]) for r in records] == [
        ("r-1", "supported", "Claim 0."),
        ("r-1", "partial", "Claim 1."),
    ]
    assert records[0]["passages"][0]["path"] == "book/ch10.md"
    assert skipped == {"sentences without a resolving citation": 1, "no single matching trace": 1}


def test_sample_takes_every_flagged_sentence_and_weights_supported() -> None:
    records = [{"verdict": "unsupported", "n": i} for i in range(3)] + [
        {"verdict": "supported", "n": i} for i in range(10)
    ]
    chosen = claimaudit.sample(records, size=5)
    assert sum(c["verdict"] != "supported" for c in chosen) == 3
    supported = [c for c in chosen if c["verdict"] == "supported"]
    assert len(supported) == 2 and all(c["weight"] == 5.0 for c in supported)
    assert claimaudit.sample(records, size=5) == chosen


def test_weighted_kappa_matches_plain_kappa_with_equal_weights() -> None:
    a = ["supported", "partial", "supported", "unsupported"]
    b = ["supported", "supported", "supported", "unsupported"]
    plain = audit.kappa_interval(a, b, claimaudit.LABELS).mean
    assert claimaudit.weighted_kappa(a, b, [1, 1, 1, 1], claimaudit.LABELS) == pytest.approx(plain)
    assert math.isnan(claimaudit.weighted_kappa(a, b, [0, 0, 0, 0], claimaudit.LABELS))


def test_recall_weights_missed_errors() -> None:
    verifier = ["supported", "unsupported", "supported"]
    human = ["unsupported", "unsupported", "supported"]
    assert claimaudit.recall(verifier, human, [9.0, 1.0, 9.0]) == pytest.approx(0.1)


def items() -> list[dict[str, object]]:
    passages = [{**SOURCES[0], "path": "p"}]
    out = []
    for i, v in enumerate(["supported", "supported", "partial", "unsupported", "unsupported", "supported"]):
        out.append(
            {
                "item": f"C{i:03d}",
                "verdict": v,
                "weight": 2.0 if v == "supported" else 1.0,
                "sentence": f"s{i}",
                "passages": passages,
            }
        )
    return out


def test_analysis_and_claim_rows_skip_skipped_items() -> None:
    human = {
        "C000": "supported",
        "C001": "partial",
        "C002": "partial",
        "C003": "unsupported",
        "C004": "skip",
        "C005": "supported",
    }
    lines = claimaudit.analysis(items(), human)
    assert lines[0].startswith("Labelled 5 of 6 items (1 skipped)")
    rows = claimaudit.claim_rows(items(), human)
    assert len(rows) == 5
    assert rows[1] == {
        "id": "C001",
        "claim": "s1",
        "label": "partial",
        "construction": "answer-sentence:supported",
        "premise": {"document_id": "d1", "start": 4, "text": "lifetimes"},
        "labeller": "human-blind",
    }


def test_sheet_shows_no_verdict() -> None:
    text = claimaudit.sheet("t", [{**items()[3]}])
    assert "unsupported" not in text.split("## Rubric")[0]
    assert "C003" in text and "verdict" not in text.lower()

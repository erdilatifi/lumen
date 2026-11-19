import pytest

from lumen_lab.external import Corpus, Document, Located, compare, locate, match_results, pack, report, score
from lumen_lab.spans import Span

TEXT = "Ownership rules.\n\nEach value in Rust has an owner.   There can only be one owner at a time."
DOCS = [
    Document("d1", "/corpus/book/ch04-01.md", TEXT),
    Document("d2", "/corpus/book/ch10.md", "Traits define shared behaviour."),
]
GOLD_START = TEXT.index("Each value")
GOLD_END = GOLD_START + len("Each value in Rust has an owner.")
CASES = [
    {
        "id": "q1",
        "question": "Who owns a value in Rust?",
        "kind": "factual",
        "gold_spans": [{"document_id": "d1", "start": GOLD_START, "end": GOLD_END}],
    },
    {"id": "q2", "question": "What is the capital of France?", "kind": "unanswerable", "gold_spans": []},
]


def test_locate_finds_exact_text_and_whitespace_variants() -> None:
    corpus = Corpus(DOCS)
    exact = locate({"text": "Each value in Rust has an owner."}, corpus)
    assert exact.how == "exact" and exact.span == Span("d1", GOLD_START, GOLD_END)
    squeezed = locate({"text": "has an owner. There can only\nbe one owner"}, corpus)
    assert squeezed.how == "whitespace" and squeezed.span is not None
    assert TEXT[squeezed.span.start : squeezed.span.end] == "has an owner.   There can only be one owner"
    assert locate({"text": "not in the corpus"}, corpus).how == "unlocated"


def test_locate_takes_offsets_and_resolves_documents_by_uri_suffix() -> None:
    corpus = Corpus(DOCS)
    by_offsets = locate({"document": "book/ch04-01.md", "start": 0, "end": 16}, corpus)
    assert by_offsets == Located(Span("d1", 0, 16), "offsets", 3)
    assert corpus.resolve("book\\ch10.md") == [DOCS[1]]
    assert corpus.resolve("d2") == [DOCS[1]]
    scoped = locate({"document": "ch10.md", "text": "Each value"}, corpus)
    assert scoped.how == "unlocated"


def test_pack_respects_the_budget_and_charges_overlap_once() -> None:
    a = Located(Span("d", 0, 100), "exact", 20)
    overlapping = Located(Span("d", 50, 150), "exact", 20)
    too_big = Located(Span("e", 0, 100), "exact", 15)
    small = Located(None, "unlocated", 5)
    assert pack([a, overlapping, too_big, small], 35) == [a, overlapping, small]


def test_results_match_by_id_or_question_text() -> None:
    results = [
        {"id": "q1", "passages": [{"text": "x"}]},
        {"question": "  what is the CAPITAL of france? ", "passages": []},
        {"id": "nope", "passages": []},
    ]
    matched, unknown = match_results(CASES, results)
    assert set(matched) == {"q1", "q2"} and unknown == 1


def test_score_ranks_evidence_and_reports_intervals() -> None:
    results = [
        {
            "id": "q1",
            "passages": [
                {"text": "Traits define shared behaviour."},
                {"document": "ch04-01.md", "text": "Each value in Rust has an owner."},
            ],
        },
        {"id": "q2", "passages": [{"text": "Ownership rules."}]},
    ]
    result = score(CASES, DOCS, results, budget=2000)
    metrics = result["metrics"]
    assert metrics["recall_at_budget"].mean == 1.0
    assert metrics["mrr"].mean == 0.5
    assert metrics["context_precision"].mean == pytest.approx(0.5)
    assert metrics["mrr"].n == 1 and result["answered"] == 2
    assert result["located"] == {"exact": 3}
    text = report("demo", "template", result)
    assert "| MRR | 0.500 [0.500, 0.500] | 1 |" in text and "Data source: **template**" in text


def test_budget_cuts_late_evidence() -> None:
    noise = {"text": "Traits define shared behaviour."}
    evidence = {"text": "Each value in Rust has an owner."}
    result = score(CASES[:1], DOCS, [{"id": "q1", "passages": [noise, evidence]}], budget=5)
    assert result["metrics"]["recall_at_budget"].mean == 0.0
    assert result["metrics"]["mrr"].mean == 0.5


def test_compare_lists_questions_that_lost_or_gained_evidence() -> None:
    evidence = {"text": "Each value in Rust has an owner."}
    noise = {"text": "Traits define shared behaviour."}
    before = score(CASES, DOCS, [{"id": "q1", "passages": [evidence]}], budget=2000)
    after = score(CASES, DOCS, [{"id": "q1", "passages": [noise]}], budget=2000)
    text = compare(before, after, "before")
    assert "## Against before" in text
    assert "| recall_at_budget | -1.000 [-1.000, -1.000] | 1.000 | nan | not distinguishable |" in text
    assert "Evidence lost: 1 of 1 questions. q1 (1.00 → 0.00)" in text
    assert "Evidence gained: 0 of 1 questions." in text

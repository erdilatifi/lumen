from lumen_lab import training


def test_pairs_pick_the_chunk_that_holds_most_of_the_gold_span() -> None:
    chunks = [
        {"id": "a", "document_id": "d", "start": 0, "end": 100, "text": "first"},
        {"id": "b", "document_id": "d", "start": 90, "end": 200, "text": "second"},
        {"id": "c", "document_id": "e", "start": 0, "end": 300, "text": "other doc"},
    ]
    cases = [
        {
            "question": "q1",
            "gold_spans": [{"document_id": "d", "start": 95, "end": 150}],
            "split": "train",
            "kind": "factual",
            "source": "template",
        },
        {"question": "q2", "gold_spans": [], "split": "test", "kind": "unanswerable", "source": "template"},
        {
            "question": "q3",
            "gold_spans": [{"document_id": "zz", "start": 0, "end": 5}],
            "split": "train",
            "kind": "factual",
            "source": "template",
        },
    ]
    [pair] = training.pairs(cases, chunks)
    assert pair["positive_id"] == "b"
    assert pair["positive"] == "second"

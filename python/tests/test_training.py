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


BODY = (
    "Enums give you a way of saying a value is one of a possible set of values in your program. "
    "Each variant can hold different kinds and amounts of data that belong to that variant alone. "
    "Pattern matching on an enum makes the compiler check that every single variant is handled."
)


def chunk(id: str, document_id: str, heading: str) -> dict[str, object]:
    return {
        "id": id,
        "document_id": document_id,
        "start": int(id[1:]) * 100,
        "text": f"## {heading}\n\n{BODY}",
    }


def test_self_supervised_pairs_come_from_train_documents_only() -> None:
    uris = {"a": "doc0.md", "b": "doc1.md", "t": "doc5.md"}
    chunks = [
        chunk("a2", "a", "Defining an `Enum`"),
        chunk("a1", "a", "Defining an `Enum`"),
        chunk("b1", "b", "Summary of this"),
        chunk("a3", "a", "Summary of this"),
        chunk("t1", "t", "Held out section"),
    ]
    rows = training.self_supervised(chunks, uris)
    assert {r["document_id"] for r in rows} == {"a", "b"}
    headings = [(r["question"], r["positive_id"]) for r in rows if r["kind"] == "heading"]
    assert headings == [("Defining an Enum", "a1")]
    for r in (r for r in rows if r["kind"] == "cloze"):
        assert r["question"] not in r["positive"]
        assert r["question"] in BODY


def test_adaptation_draws_pairs_from_every_split_but_trains_on_them_only() -> None:
    uris = {"a": "doc0.md", "t": "doc5.md"}
    chunks = [chunk("a1", "a", "Defining an Enum"), chunk("t1", "t", "Held out section")]
    rows = training.self_supervised(chunks, uris, ("train", "dev", "test"))
    assert {r["document_id"] for r in rows} == {"a", "t"}
    assert {r["split"] for r in rows} == {"train"}

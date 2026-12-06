from typing import Any

from lumen_lab import exactset

PASSAGE = "Critics say the cache is cleared every single day. It is not."


def item(**changes: Any) -> dict[str, Any]:
    base: dict[str, Any] = {
        "id": "x-1",
        "question": "How often is the cache cleared?",
        "passages": [PASSAGE],
        "answer": "Short answer. The cache is cleared every single day.",
        "quote_sentence": "The cache is cleared every single day.",
        "quote_passage": 0,
        "context_error": True,
        "cause": "attribution",
    }
    return {**base, **changes}


def test_valid_item_gets_offsets() -> None:
    passage = "The cache is cleared every single day. Nothing else."
    kept, dropped = exactset.validate([item(passages=[passage])])
    assert not dropped
    assert kept[0]["answer_quote"] == [14, 52]
    assert kept[0]["quote"] == {"passage": 0, "start": 0, "end": 38}


def test_quote_without_final_punctuation_in_passage() -> None:
    kept, dropped = exactset.validate([item(passages=["Say: the cache is cleared every single day, it is"])])
    assert not kept and dropped["passage-span"] == 1
    kept, _ = exactset.validate([item(passages=["X. The cache is cleared every single day"])])
    assert kept[0]["quote"] == {"passage": 0, "start": 3, "end": 40}


def test_drops_are_counted_by_reason() -> None:
    items = [
        item(cause="clean"),
        item(id="x-2", quote_sentence="Short answer."),
        item(id="x-3", answer="The cache is cleared every single day. Again The cache is cleared every single day."),
        item(id="x-4", quote_passage=3),
        item(id="x-5", passages=["The cache is cleared every single day. The cache is cleared every single day."]),
        item(id="x-6", passages=["The cache is cleared every single daylight."]),
        item(id="x-7", passages=["Unrelated text."]),
    ]
    kept, dropped = exactset.validate([*items, item(id="x-8", passages=["The cache is cleared every single day."])])
    assert [k["id"] for k in kept] == ["x-8"]
    assert dropped == {
        "cause": 1,
        "short-quote": 1,
        "answer-span": 1,
        "quote-passage": 1,
        "passage-span": 2,
        "no-match": 1,
    }


def test_duplicate_ids_are_dropped() -> None:
    passage = "The cache is cleared every single day."
    kept, dropped = exactset.validate([item(passages=[passage]), item(passages=[passage])])
    assert len(kept) == 1 and dropped["duplicate-id"] == 1


def test_quote_must_be_a_whole_answer_sentence() -> None:
    kept, dropped = exactset.validate([item(answer="So The cache is cleared every single day.")])
    assert not kept and dropped["answer-span"] == 1


def test_drops_are_counted_per_label() -> None:
    passage = "The cache is cleared every single day."
    items = [
        item(passages=[passage]),
        item(id="x-2", passages=["Unrelated text."]),
        item(id="x-3", context_error=False, cause="clean", passages=["Unrelated text."]),
        {"id": "x-4"},
    ]
    kept, dropped = exactset.validate(items)
    report = exactset.summary(items, kept, dropped, 0)
    assert report["dropped_by_label"] == {"clean": 1, "error": 1, "unlabelled": 1}

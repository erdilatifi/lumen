import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "benchmarks" / "labels" / "ground"))

import ground

ROW = {
    "question": "How big is the stack?",
    "answer": "The default stack is 2 MiB. It is set per thread.",
    "gold_spans": [{"uri": "a.md", "start": 0, "end": 10, "text": "The default stack is 2 MiB."}],
}


def test_each_sentence_becomes_an_item_in_one_split() -> None:
    rows = ground.items([ROW], "rust", "seed")
    originals = [r for r in rows if not r["id"].endswith("-e")]
    assert [r["answer_sentence"] for r in originals] == ["The default stack is 2 MiB.", "It is set per thread."]
    assert len({r["split"] for r in rows}) == 1


def test_edits_change_a_value_or_negate() -> None:
    assert ground.edit("The stack is 2 MiB.") == "The stack is 5 MiB."
    assert ground.edit("It is set per thread.") == "It is not set per thread."


def test_kappa_lists_the_disagreements() -> None:
    first = {"a": "supported", "b": "absent"}
    result = ground.kappa(first, {"a": "supported", "b": "partial"})
    assert result["disagreements"] == ["b"]
    assert ground.kappa(first, first)["kappa"] == 1.0

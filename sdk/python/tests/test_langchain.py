from __future__ import annotations

from typing import Any

import pytest
from conftest import fake_checker, need, needs_binary, report_with

need("langchain", "langchain_core")

from langchain_core.documents import Document
from langchain_core.runnables import RunnableLambda

from lumen_verify.langchain import GroundingCheck, UngroundedAnswer

PASSAGE = "The cache is flushed when the server stops."


def test_documents_and_strings_reach_the_checker() -> None:
    seen: list[object] = []

    def checker(answer: str, passages: object, **options: object) -> dict[str, object]:
        seen.append(passages)
        return report_with("supported")

    step = GroundingCheck(checker=checker)
    out = step.invoke({"answer": "A.", "documents": [Document(page_content="one", id="d1"), "two"]})
    assert out["grounded"] is True
    assert seen == [[{"id": "d1", "text": "one"}, {"id": "p2", "text": "two"}]]


def test_ungrounded_answer_is_flagged_not_raised_by_default() -> None:
    step = GroundingCheck(checker=fake_checker(report_with("supported", "unsupported")))
    out = step.invoke({"answer": "A. B.", "context": [PASSAGE], "question": "Q?"})
    assert out["grounded"] is False
    assert out["grounding"].failures[0].text == "Sentence number 2."
    assert out["question"] == "Q?"


def test_raise_on_ungrounded_carries_the_explanation() -> None:
    step = GroundingCheck(raise_on_ungrounded=True, checker=fake_checker(report_with("uncertain")))
    with pytest.raises(UngroundedAnswer, match="abstained"):
        step.invoke({"answer": "A.", "documents": [PASSAGE]})


def test_composes_in_a_chain_and_batches() -> None:
    step = GroundingCheck(checker=fake_checker(report_with("supported")))

    def prepare(answer: str) -> dict[str, Any]:
        return {"answer": answer, "documents": [PASSAGE]}

    chain = RunnableLambda(prepare) | step
    assert chain.invoke("A.")["grounded"] is True
    assert [o["grounded"] for o in chain.batch(["A.", "B."])] == [True, True]


@needs_binary
def test_real_verifier(lexical: None) -> None:
    step = GroundingCheck()
    assert step.invoke({"answer": PASSAGE, "documents": [PASSAGE]})["grounded"] is True
    assert (
        step.invoke({"answer": "The moon is made of cheese.", "documents": [PASSAGE]})["grounded"]
        is False
    )


def test_a_single_context_string_is_one_passage_not_one_per_character() -> None:
    seen: list[object] = []

    def checker(answer: str, passages: object, **options: object) -> dict[str, object]:
        seen.append(passages)
        return report_with("supported")

    GroundingCheck(checker=checker).invoke({"answer": "A.", "context": PASSAGE})
    assert seen == [[{"id": "p1", "text": PASSAGE}]]

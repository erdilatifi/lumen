from __future__ import annotations

import asyncio

import pytest
from conftest import fake_checker, need, needs_binary, report_with

need("llamaindex", "llama_index.core")

from llama_index.core.evaluation import BaseEvaluator

from lumen_verify.llamaindex import GroundingEvaluator

PASSAGE = "The cache is flushed when the server stops."


def test_passing_result() -> None:
    evaluator = GroundingEvaluator(checker=fake_checker(report_with("supported")))
    result = evaluator.evaluate(query="Q?", response="A.", contexts=[PASSAGE])
    assert isinstance(evaluator, BaseEvaluator)
    assert result.passing is True
    assert result.score == 1.0
    assert result.contexts == [PASSAGE]


def test_failing_result_explains_the_sentence() -> None:
    evaluator = GroundingEvaluator(checker=fake_checker(report_with("supported", "unsupported")))
    result = asyncio.run(evaluator.aevaluate(response="A. B.", contexts=[PASSAGE]))
    assert result.passing is False
    assert result.score == 0.5
    assert result.feedback is not None
    assert "Sentence number 2." in result.feedback


def test_missing_contexts_is_an_error() -> None:
    evaluator = GroundingEvaluator(checker=fake_checker(report_with("supported")))
    with pytest.raises(ValueError, match="contexts"):
        evaluator.evaluate(response="A.")


@needs_binary
def test_real_verifier(lexical: None) -> None:
    evaluator = GroundingEvaluator()
    assert evaluator.evaluate(response=PASSAGE, contexts=[PASSAGE]).passing is True
    assert (
        evaluator.evaluate(response="The moon is made of cheese.", contexts=[PASSAGE]).passing
        is False
    )

from __future__ import annotations

import pytest
from conftest import fake_checker, need, needs_binary, report_with

need("deepeval", "deepeval")

from deepeval.test_case import LLMTestCase

from lumen_verify.deepeval import LumenGroundingMetric

PASSAGE = "The cache is flushed when the server stops."


def case(answer: str) -> LLMTestCase:
    return LLMTestCase(input="Q?", actual_output=answer, retrieval_context=[PASSAGE])


def test_measure_sets_score_reason_and_success() -> None:
    metric = LumenGroundingMetric(checker=fake_checker(report_with("supported", "unsupported")))
    assert metric.measure(case("A. B.")) == 0.5
    assert metric.is_successful() is False
    assert metric.reason is not None
    assert "Sentence number 2." in metric.reason


def test_threshold_decides_success() -> None:
    metric = LumenGroundingMetric(
        threshold=0.5, checker=fake_checker(report_with("supported", "unsupported"))
    )
    metric.measure(case("A. B."))
    assert metric.is_successful() is True


def test_name_and_missing_context() -> None:
    metric = LumenGroundingMetric(checker=fake_checker(report_with("supported")))
    assert metric.__name__ == "Lumen Grounding"
    with pytest.raises(ValueError, match="retrieval_context"):
        metric.measure(LLMTestCase(input="Q?", actual_output="A."))


@needs_binary
def test_real_verifier(lexical: None) -> None:
    metric = LumenGroundingMetric()
    assert metric.measure(case(PASSAGE)) == 1.0
    assert metric.measure(case("The moon is made of cheese.")) == 0.0

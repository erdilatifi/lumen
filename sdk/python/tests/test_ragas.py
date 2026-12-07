from __future__ import annotations

import asyncio

import pytest
from conftest import fake_checker, need, needs_binary, report_with

need("ragas", "ragas")

from ragas.dataset_schema import SingleTurnSample

from lumen_verify.ragas import LumenGrounding

PASSAGE = "The cache is flushed when the server stops."


@pytest.fixture(autouse=True)
def no_telemetry(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("RAGAS_DO_NOT_TRACK", "true")


def sample(response: str) -> SingleTurnSample:
    return SingleTurnSample(user_input="Q?", response=response, retrieved_contexts=[PASSAGE])


def test_score_is_the_share_of_grounded_sentences() -> None:
    metric = LumenGrounding(checker=fake_checker(report_with("supported", "unsupported")))
    assert metric.single_turn_score(sample("A. B.")) == 0.5


def test_async_score_and_required_columns() -> None:
    metric = LumenGrounding(checker=fake_checker(report_with("supported")))
    assert asyncio.run(metric.single_turn_ascore(sample("A."))) == 1.0
    assert "retrieved_contexts" in next(iter(metric.get_required_columns().values()))


@needs_binary
def test_real_verifier(lexical: None) -> None:
    metric = LumenGrounding()
    assert metric.single_turn_score(sample(PASSAGE)) == 1.0
    assert metric.single_turn_score(sample("The moon is made of cheese.")) == 0.0

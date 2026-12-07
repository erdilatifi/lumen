from __future__ import annotations

from conftest import fake_checker, need, needs_binary, report_with

need("haystack", "haystack")

from haystack import Document, Pipeline

from lumen_verify.haystack import GroundingChecker

PASSAGE = "The cache is flushed when the server stops."


def test_run_reports_failures() -> None:
    checker = GroundingChecker(checker=fake_checker(report_with("supported", "unsupported")))
    out = checker.run(answer="A. B.", documents=[Document(content=PASSAGE)], query="Q?")
    assert out["grounded"] is False
    assert out["score"] == 0.5
    assert out["failures"][0]["text"] == "Sentence number 2."
    assert out["failures"][0]["reasons"] == ["no_entailing_passage"]


def test_runs_inside_a_pipeline() -> None:
    pipeline = Pipeline()
    pipeline.add_component(
        "ground", GroundingChecker(checker=fake_checker(report_with("supported")))
    )
    out = pipeline.run({"ground": {"answer": "A.", "documents": [Document(content=PASSAGE)]}})
    assert out["ground"]["grounded"] is True
    assert out["ground"]["status"] == "supported"


@needs_binary
def test_real_verifier(lexical: None) -> None:
    checker = GroundingChecker()
    docs = [Document(content=PASSAGE)]
    assert checker.run(answer=PASSAGE, documents=docs)["grounded"] is True
    assert checker.run(answer="The moon is made of cheese.", documents=docs)["grounded"] is False

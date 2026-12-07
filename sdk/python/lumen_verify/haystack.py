from __future__ import annotations

from typing import Any

from haystack import Document, component

from lumen_verify.grounding import Checker, ground, passages_from


@component
class GroundingChecker:
    def __init__(
        self,
        *,
        assurance: str = "standard",
        allow_uncertain: bool = False,
        min_score: float | None = None,
        timeout: float = 300.0,
        checker: Checker | None = None,
    ) -> None:
        self.assurance = assurance
        self.allow_uncertain = allow_uncertain
        self.min_score = min_score
        self.timeout = timeout
        self.checker = checker

    @component.output_types(
        grounded=bool, score=float, status=str, failures=list[dict[str, Any]], report=dict[str, Any]
    )
    def run(
        self, answer: str, documents: list[Document], query: str | None = None
    ) -> dict[str, Any]:
        result = ground(
            answer,
            passages_from([(document.id, document.content or "") for document in documents]),
            question=query,
            assurance=self.assurance,
            allow_uncertain=self.allow_uncertain,
            min_score=self.min_score,
            timeout=self.timeout,
            checker=self.checker,
        )
        return {
            "grounded": result.grounded,
            "score": result.score,
            "status": result.status,
            "failures": [
                {
                    "index": sentence.index,
                    "text": sentence.text,
                    "verdict": sentence.verdict,
                    "score": sentence.score,
                    "reasons": list(sentence.reasons),
                }
                for sentence in result.failures
            ],
            "report": result.report,
        }

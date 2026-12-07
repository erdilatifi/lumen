from __future__ import annotations

from deepeval.metrics import BaseMetric
from deepeval.test_case import LLMTestCase

from lumen_verify.grounding import Checker, ground, passages_from


class LumenGroundingMetric(BaseMetric):
    def __init__(
        self,
        threshold: float = 1.0,
        *,
        assurance: str = "standard",
        allow_uncertain: bool = False,
        min_score: float | None = None,
        timeout: float = 300.0,
        checker: Checker | None = None,
    ) -> None:
        self.threshold = threshold
        self.cutoff = threshold
        self.assurance = assurance
        self.allow_uncertain = allow_uncertain
        self.min_score = min_score
        self.timeout = timeout
        self.checker = checker
        self.async_mode = False
        self.include_reason = True
        self.strict_mode = False
        self.verbose_mode = False

    def measure(self, test_case: LLMTestCase, *args: object, **kwargs: object) -> float:
        context = test_case.retrieval_context or test_case.context
        if not context:
            raise ValueError("retrieval_context is required")
        result = ground(
            test_case.actual_output or "",
            passages_from([(None, str(text)) for text in context]),
            question=test_case.input,
            assurance=self.assurance,
            allow_uncertain=self.allow_uncertain,
            min_score=self.min_score,
            timeout=self.timeout,
            checker=self.checker,
        )
        self.score = result.score
        self.reason = result.explain()
        self.success = self.score >= self.cutoff
        return self.score

    async def a_measure(self, test_case: LLMTestCase, *args: object, **kwargs: object) -> float:
        import asyncio

        return await asyncio.to_thread(self.measure, test_case)

    def is_successful(self) -> bool:
        return bool(self.success)

    @property
    def __name__(self) -> str:
        return "Lumen Grounding"

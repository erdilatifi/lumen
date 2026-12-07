from __future__ import annotations

import asyncio
from collections.abc import Sequence
from typing import Any

from llama_index.core.evaluation import BaseEvaluator, EvaluationResult
from llama_index.core.prompts.mixin import PromptDictType

from lumen_verify.grounding import Checker, ground, passages_from


class GroundingEvaluator(BaseEvaluator):
    def __init__(
        self,
        *,
        assurance: str = "standard",
        allow_uncertain: bool = False,
        min_score: float | None = None,
        timeout: float = 300.0,
        checker: Checker | None = None,
    ) -> None:
        self._assurance = assurance
        self._allow_uncertain = allow_uncertain
        self._min_score = min_score
        self._timeout = timeout
        self._checker = checker

    def _get_prompts(self) -> PromptDictType:
        return {}

    def _update_prompts(self, prompts_dict: PromptDictType) -> None:
        return None

    async def aevaluate(
        self,
        query: str | None = None,
        response: str | None = None,
        contexts: Sequence[str] | None = None,
        **kwargs: Any,
    ) -> EvaluationResult:
        if response is None or contexts is None:
            raise ValueError("response and contexts are required")
        result = await asyncio.to_thread(
            ground,
            response,
            passages_from([(None, text) for text in contexts]),
            question=query,
            assurance=self._assurance,
            allow_uncertain=self._allow_uncertain,
            min_score=self._min_score,
            timeout=self._timeout,
            checker=self._checker,
        )
        return EvaluationResult(
            query=query,
            response=response,
            contexts=list(contexts),
            passing=result.grounded,
            score=result.score,
            feedback=result.explain(),
        )

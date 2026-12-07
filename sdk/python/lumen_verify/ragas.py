from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

from ragas.dataset_schema import SingleTurnSample
from ragas.metrics.base import MetricType, SingleTurnMetric
from ragas.run_config import RunConfig

from lumen_verify.grounding import Checker, ground, passages_from


@dataclass
class LumenGrounding(SingleTurnMetric):
    name: str = "lumen_grounding"
    assurance: str = "standard"
    allow_uncertain: bool = False
    min_score: float | None = None
    timeout: float = 300.0
    checker: Checker | None = None
    _required_columns: dict[MetricType, set[str]] = field(
        default_factory=lambda: {
            MetricType.SINGLE_TURN: {"user_input", "response", "retrieved_contexts"}
        }
    )

    def init(self, run_config: RunConfig) -> None:
        return None

    async def _single_turn_ascore(self, sample: SingleTurnSample, callbacks: Any) -> float:
        import asyncio

        if sample.response is None or sample.retrieved_contexts is None:
            raise ValueError("response and retrieved_contexts are required")
        result = await asyncio.to_thread(
            ground,
            sample.response,
            passages_from([(None, text) for text in sample.retrieved_contexts]),
            question=sample.user_input,
            assurance=self.assurance,
            allow_uncertain=self.allow_uncertain,
            min_score=self.min_score,
            timeout=self.timeout,
            checker=self.checker,
        )
        return result.score

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from langchain_core.documents import Document
from langchain_core.runnables import Runnable, RunnableConfig

from lumen_verify.grounding import Checker, Grounding, ground, passages_from


class UngroundedAnswer(ValueError):
    def __init__(self, grounding: Grounding) -> None:
        super().__init__(grounding.explain())
        self.grounding = grounding


class GroundingCheck(Runnable[Mapping[str, Any], dict[str, Any]]):
    def __init__(
        self,
        *,
        assurance: str = "standard",
        allow_uncertain: bool = False,
        min_score: float | None = None,
        raise_on_ungrounded: bool = False,
        timeout: float = 300.0,
        checker: Checker | None = None,
    ) -> None:
        self.assurance = assurance
        self.allow_uncertain = allow_uncertain
        self.min_score = min_score
        self.raise_on_ungrounded = raise_on_ungrounded
        self.timeout = timeout
        self.checker = checker

    def invoke(
        self,
        input: Mapping[str, Any],
        config: RunnableConfig | None = None,
        **kwargs: Any,
    ) -> dict[str, Any]:
        documents = input.get("documents", input.get("context", []))
        if isinstance(documents, (str, Document)):
            documents = [documents]
        result = ground(
            str(input["answer"]),
            passages_from([_document(item) for item in documents]),
            question=input.get("question"),
            assurance=self.assurance,
            allow_uncertain=self.allow_uncertain,
            min_score=self.min_score,
            timeout=self.timeout,
            checker=self.checker,
        )
        if self.raise_on_ungrounded and not result.grounded:
            raise UngroundedAnswer(result)
        return {**input, "grounding": result, "grounded": result.grounded}


def _document(item: Document | str) -> tuple[str | None, str]:
    if isinstance(item, str):
        return None, item
    name = item.id or item.metadata.get("source")
    return (str(name) if name else None), item.page_content

from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from typing import Any, Union

from lumen_verify._sidecar import check

Passage = Union[str, dict[str, str]]
Checker = Callable[..., dict[str, Any]]

SUPPORTED = "supported"
UNCERTAIN = "uncertain"
ACCEPTED_BY_DEFAULT = frozenset({SUPPORTED})


@dataclass(frozen=True)
class SentenceResult:
    index: int
    text: str
    verdict: str
    score: float
    reasons: tuple[str, ...]
    sources: tuple[str, ...]

    @property
    def abstained(self) -> bool:
        return self.verdict == UNCERTAIN

    def describe(self) -> str:
        label = "abstained" if self.abstained else self.verdict
        line = f'sentence {self.index + 1} [{label}] score {self.score:.3f}: "{self.text}"'
        if self.reasons:
            line += f"\n    reasons: {', '.join(self.reasons)}"
        if self.sources:
            line += f"\n    closest passages: {', '.join(self.sources)}"
        return line


@dataclass(frozen=True)
class Grounding:
    status: str
    sentences: tuple[SentenceResult, ...]
    failures: tuple[SentenceResult, ...]
    report: dict[str, Any] = field(repr=False)

    @property
    def grounded(self) -> bool:
        return not self.failures

    @property
    def score(self) -> float:
        if not self.sentences:
            return 1.0
        return (len(self.sentences) - len(self.failures)) / len(self.sentences)

    def explain(self) -> str:
        if self.grounded:
            return f"every sentence is grounded (status: {self.status})"
        head = (
            f"{len(self.failures)} of {len(self.sentences)} sentences are not grounded "
            f"in the passages (status: {self.status})"
        )
        return "\n".join([head, *(sentence.describe() for sentence in self.failures)])


def ground(
    answer: str,
    passages: Sequence[Passage],
    *,
    question: str | None = None,
    assurance: str = "standard",
    allow_uncertain: bool = False,
    min_score: float | None = None,
    timeout: float = 300.0,
    checker: Checker | None = None,
) -> Grounding:
    run = checker or check
    report = run(answer, passages, question=question, assurance=assurance, timeout=timeout)
    accepted = ACCEPTED_BY_DEFAULT | ({UNCERTAIN} if allow_uncertain else set())
    sentences = tuple(_sentence(item) for item in report["sentences"])
    failures = tuple(
        sentence
        for sentence in sentences
        if sentence.verdict not in accepted
        or (min_score is not None and sentence.score < min_score)
    )
    return Grounding(report["status"], sentences, failures, report)


def _sentence(item: dict[str, Any]) -> SentenceResult:
    sources: list[str] = []
    for evidence in item.get("evidence", []):
        name = evidence.get("passage")
        if name is not None and name not in sources:
            sources.append(name)
    return SentenceResult(
        index=item["index"],
        text=item["text"],
        verdict=item["verdict"],
        score=float(item["score"]),
        reasons=tuple(item.get("reasons", [])),
        sources=tuple(sources),
    )


def assert_grounded(
    answer: str,
    passages: Sequence[Passage],
    *,
    question: str | None = None,
    assurance: str = "standard",
    allow_uncertain: bool = False,
    min_score: float | None = None,
    timeout: float = 300.0,
    checker: Checker | None = None,
) -> Grounding:
    __tracebackhide__ = True
    result = ground(
        answer,
        passages,
        question=question,
        assurance=assurance,
        allow_uncertain=allow_uncertain,
        min_score=min_score,
        timeout=timeout,
        checker=checker,
    )
    if not result.grounded:
        raise AssertionError(result.explain())
    return result


def passages_from(items: Sequence[tuple[str | None, str]]) -> list[dict[str, str]]:
    seen: set[str] = set()
    passages: list[dict[str, str]] = []
    for position, (name, text) in enumerate(items, start=1):
        label = name or f"p{position}"
        if label in seen:
            label = f"{label}#{position}"
        seen.add(label)
        passages.append({"id": label, "text": text})
    return passages

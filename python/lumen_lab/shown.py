from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from typing import Any

DEFAULT_ABSTAIN = "No answer: the evidence was too weak."


@dataclass(frozen=True)
class Shown:
    text: str
    status: str

    @property
    def answered(self) -> bool:
        return self.status in ("verified", "provisional")


def status_of(done: Mapping[str, Any]) -> str:
    return str(done.get("status") or ("abstained" if done.get("abstained") else "provisional"))


def settle(done: Mapping[str, Any], abstain_message: str | None) -> Shown | None:
    status = status_of(done)
    if status == "failed":
        return None
    if status == "abstained":
        return Shown(abstain_message or DEFAULT_ABSTAIN, status)
    if status == "verified":
        return Shown(done.get("verified_answer") or "", status)
    return Shown(done.get("verified_answer") or done.get("answer") or "", status)


def shown_answer(events: Iterable[Mapping[str, Any]]) -> Shown | None:
    abstain_message = None
    for event in events:
        if event["type"] == "error":
            return None
        if event["type"] == "abstain":
            abstain_message = event.get("message")
        if event["type"] == "done":
            return settle(event, abstain_message)
    return None


def graded(row: Mapping[str, Any]) -> str:
    return str(row["shown"] if "shown" in row else row.get("answer") or "")

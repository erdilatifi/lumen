import hashlib
import re
from collections.abc import Sequence
from typing import Any

from lumen_lab.repair.proxy import Call

REFUSAL = "I cannot answer this from the indexed documents."
CITED = re.compile(r"\[(S\d+)\]")


class StepFailed(Exception):
    pass


def sha(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()


def cited(text: str) -> list[str]:
    return list(dict.fromkeys(CITED.findall(text)))


def _of(events: Sequence[dict[str, Any]], kind: str) -> list[dict[str, Any]]:
    return [e for e in events if e["type"] == kind]


def _finished(events: Sequence[dict[str, Any]]) -> tuple[dict[str, Any], dict[str, Any]]:
    retrieved, done = _of(events, "retrieval"), _of(events, "done")
    if len(retrieved) != 1 or len(done) != 1 or _of(events, "error") or done[0].get("error"):
        raise StepFailed("server_failed")
    if done[0]["generator"].startswith("extractive"):
        raise StepFailed("generator_failed")
    return retrieved[0], done[0]


def check_draft(events: Sequence[dict[str, Any]], failures: Sequence[str]) -> None:
    if failures:
        raise StepFailed(failures[0])
    _finished(events)


def _abstained(events: Sequence[dict[str, Any]], done: dict[str, Any], refused: bool) -> dict[str, Any] | None:
    if done["status"] == "verified":
        return None
    reasons = _of(events, "abstain")
    if done["status"] != "abstained" or len(reasons) != 1:
        raise StepFailed("server_failed")
    stage = "retrieval" if done["generator"] == "none" else "refusal" if refused else "check"
    return {"stage": stage, "reason": reasons[0]["reason"]}


def _repairs(done: dict[str, Any]) -> list[dict[str, Any]]:
    rows, elapsed = [], 0.0
    for repair in done.get("repairs", []):
        elapsed += repair["ms"]
        text = repair.get("text")
        repaired = repair["outcome"] == "repaired"
        if repaired != (text is not None):
            raise StepFailed("inconsistent")
        rows.append(
            {
                "sentence": repair["sentence_index"],
                "outcome": repair["outcome"],
                "strategy": repair["attempts"][-1]["strategy"] if repaired else None,
                "attempts": [{k: a.get(k) for k in ("strategy", "rejected", "ms")} for a in repair["attempts"]],
                "generator_calls": repair["generator_calls"],
                "ms": repair["ms"],
                "finished_ms": elapsed,
                "cited": cited(text) if text else [],
                "text_sha256": sha(text) if text else None,
                "chars": len(text) if text else 0,
            }
        )
    return rows


def _lost_a_reply(repairs: Sequence[dict[str, Any]], calls: Sequence[Call]) -> bool:
    lost = [sum(a["rejected"] == "generator_failed" for a in r["attempts"]) for r in repairs]
    if not any(lost):
        return False
    rewrites = [c for c in calls if c.kind == "rewrite"]
    if len(rewrites) != sum(r["generator_calls"] for r in repairs):
        return True
    start = 0
    for repair, count in zip(repairs, lost, strict=True):
        end = start + repair["generator_calls"]
        if count > sum(c.cut for c in rewrites[start:end]):
            return True
        start = end
    return False


def first_verdicts(record: dict[str, Any]) -> list[tuple[int, str]]:
    return [(s["sentence"], s["verdict"]) for s in record["sentences"]]


def split(
    question: str, arm: str, events: Sequence[dict[str, Any]], calls: Sequence[Call], failures: Sequence[str]
) -> tuple[dict[str, Any], dict[str, Any]]:
    if failures:
        raise StepFailed(failures[0])
    retrieved, done = _finished(events)
    draft = done["answer"]
    refused = draft.strip().startswith(REFUSAL.rstrip("."))
    abstained = _abstained(events, done, refused)
    claims = sorted(_of(events, "claim_check"), key=lambda c: c["sentence_index"])
    indexes = [c["sentence_index"] for c in claims]
    if indexes != sorted(c["sentence_index"] for c in _of(events, "citation")) or len(set(indexes)) != len(indexes):
        raise StepFailed("unchecked_sentence")
    repairs = _repairs(done)
    if _lost_a_reply(repairs, calls):
        raise StepFailed("generator_failed")
    repaired = {r["sentence"] for r in repairs if r["outcome"] == "repaired"}
    unsupported = {c["sentence_index"] for c in claims if c["verdict"] != "supported"}
    if abstained is None and set(done.get("dropped", [])) != unsupported - repaired:
        raise StepFailed("inconsistent")
    counted = [] if refused else claims
    record = {
        "question": question,
        "arm": arm,
        "status": done["status"],
        "abstained": abstained,
        "draft_sha256": sha(draft),
        "draft_chars": len(draft),
        "shown_chars": len(done.get("verified_answer") or ""),
        "draft_sentences": len(counted),
        "sentences": [
            {
                "sentence": c["sentence_index"],
                "verdict": c["verdict"],
                "status": c.get("status"),
                "cited": c["cited"],
                "released": abstained is None and c["verdict"] == "supported",
            }
            for c in counted
        ],
        "repairs": repairs,
        "sources": [{k: s[k] for k in ("tag", "document_id", "start", "end")} for s in retrieved["sources"]],
        "coverage": done.get("coverage"),
        "repair_ms": done["timings"].get("repair_ms", 0.0),
        "total_ms": done["timings"]["total_ms"],
        "calls": [vars(c) for c in calls],
    }
    texts = {
        "question": question,
        "arm": arm,
        "asked": retrieved["query"],
        "draft": draft,
        "shown": done.get("verified_answer"),
        "sentences": {str(c["sentence_index"]): c["sentence"] for c in counted},
        "repairs": {str(r["sentence_index"]): r["text"] for r in done.get("repairs", []) if r.get("text")},
        "sources": {s["tag"]: s["text"] for s in retrieved["sources"]},
    }
    return record, texts

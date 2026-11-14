import json
from collections.abc import Callable
from pathlib import Path
from typing import Any

from lumen_lab.client import Lumen
from lumen_lab.llm import Llm, parse_json

VERDICTS = ("correct", "partial", "incorrect")

JUDGE = """You grade an answer produced by a retrieval system against a reference.
Question: {question}
Reference answer: {reference}
Evidence from the source:
{evidence}

System answer:
{answer}

Grade only factual agreement with the reference and the evidence, not style or length.
"correct": the answer states what the reference states, with nothing that contradicts the evidence.
"partial": part of the reference is answered correctly and nothing stated is wrong, but something asked for is missing.
"incorrect": the answer is wrong, contradicts the evidence, or answers a different question.
Reply with JSON only: {{"verdict": "correct" | "partial" | "incorrect", "reason": "<one short sentence>"}}"""


def answer(client: Lumen, collection: str, case: dict[str, Any], provider: str, index_id: str | None) -> dict[str, Any]:
    body: dict[str, Any] = {
        "collection": collection,
        "query": case["question"],
        "provider": provider,
        "stream": False,
        "budget_tokens": 2000,
    }
    if index_id:
        body["index_id"] = index_id
    events: list[dict[str, Any]] = client.post("/v1/query", body)
    done = next((e for e in events if e["type"] == "done"), None)
    error = next((e["message"] for e in events if e["type"] == "error"), None)
    retrieval = next((e for e in events if e["type"] == "retrieval"), None)
    checks = [e for e in events if e["type"] == "claim_check"]
    abstain = next((e for e in events if e["type"] == "abstain"), None)
    return {
        "case_id": case["id"],
        "kind": case["kind"],
        "split": case["split"],
        "answer": done["answer"] if done else "",
        "abstained": bool(done and done["abstained"]),
        "abstain_reason": abstain["reason"] if abstain else None,
        "confidence": done["confidence"] if done else None,
        "coverage": done["coverage"] if done else None,
        "generator": done["generator"] if done else None,
        "signals": retrieval["signals"] if retrieval else None,
        "verdicts": [c["verdict"] for c in checks],
        "error": error or fallback_error(done),
    }


def fallback_error(done: dict[str, Any] | None) -> str | None:
    generator = str(done["generator"]) if done else ""
    return f"provider not used: {generator}" if generator.startswith("extractive") else None


def evidence(document_text: Callable[[str], str], case: dict[str, Any]) -> str:
    return "\n".join(document_text(s["document_id"])[s["start"] : s["end"]] for s in case["gold_spans"])


def judge(llm: Llm, case: dict[str, Any], row: dict[str, Any], source: str) -> dict[str, Any]:
    prompt = JUDGE.format(
        question=case["question"], reference=case.get("answer") or "", evidence=source, answer=row["answer"]
    )
    reply = parse_json(llm.chat([{"role": "user", "content": prompt}], temperature=0.0, max_tokens=200))
    verdict = str(reply.get("verdict", "")).lower()
    return {"verdict": verdict if verdict in VERDICTS else "incorrect", "reason": str(reply.get("reason", ""))}


def good(case: dict[str, Any], row: dict[str, Any]) -> bool:
    if not case["gold_spans"]:
        return False
    return bool(row.get("judge", {}).get("verdict") == "correct")


def load_rows(path: Path) -> dict[str, dict[str, Any]]:
    if not path.exists():
        return {}
    return {r["case_id"]: r for r in map(json.loads, path.read_text(encoding="utf-8").splitlines())}


def save_rows(path: Path, rows: dict[str, dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(json.dumps(r) + "\n" for r in rows.values()), encoding="utf-8")

import json
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from lumen_lab import stats
from lumen_lab.client import Lumen
from lumen_lab.llm import Llm, parse_json
from lumen_lab.shown import graded, shown_answer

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
Write the reason first and give the verdict it supports.
Reply with JSON only: {{"reason": "<one short sentence>", "verdict": "correct" | "partial" | "incorrect"}}"""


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
    final = shown_answer(events)
    failure = None if final else error or (done or {}).get("error") or "the answer stream ended before it finished"
    return {
        "case_id": case["id"],
        "kind": case["kind"],
        "split": case["split"],
        "answer": done["answer"] if done else "",
        "shown": final.text if final and final.answered else "",
        "status": final.status if final else "failed",
        "abstained": bool(done and done["abstained"]),
        "abstain_reason": abstain["reason"] if abstain else None,
        "confidence": done["confidence"] if done else None,
        "coverage": done["coverage"] if done else None,
        "generator": done["generator"] if done else None,
        "signals": retrieval["signals"] if retrieval else None,
        "verdicts": [c["verdict"] for c in checks],
        "error": failure or fallback_error(done),
    }


def fallback_error(done: dict[str, Any] | None) -> str | None:
    generator = str(done["generator"]) if done else ""
    return f"provider not used: {generator}" if generator.startswith("extractive") else None


def evidence(document_text: Callable[[str], str], case: dict[str, Any]) -> str:
    return "\n".join(document_text(s["document_id"])[s["start"] : s["end"]] for s in case["gold_spans"])


def judge(llm: Llm, case: dict[str, Any], row: dict[str, Any], source: str) -> dict[str, Any] | None:
    prompt = JUDGE.format(
        question=case["question"], reference=case.get("answer") or "", evidence=source, answer=graded(row)
    )
    reply = None
    for limit in (200, 800):
        try:
            reply = parse_json(llm.chat([{"role": "user", "content": prompt}], temperature=0.0, max_tokens=limit))
            break
        except ValueError:
            continue
    if not isinstance(reply, dict):
        return None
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


@dataclass(frozen=True)
class Summary:
    answerable: int
    unanswerable: int
    shown: int
    correct: int
    partial: int
    incorrect: int
    held_correct: int
    shown_unanswerable: int
    errors: int

    @property
    def wrong(self) -> int:
        return self.incorrect + self.shown_unanswerable

    @property
    def returned(self) -> int:
        return self.shown + self.shown_unanswerable


def verdict(row: dict[str, Any]) -> str | None:
    judged = row.get("judge")
    return str(judged["verdict"]) if judged else None


def summarize(cases: Mapping[str, dict[str, Any]], rows: Mapping[str, dict[str, Any]]) -> Summary:
    usable = [(cases[i], r) for i, r in rows.items() if i in cases and not r.get("error")]
    answerable = [(c, r) for c, r in usable if c["gold_spans"]]
    shown = [r for _, r in answerable if not r["abstained"]]
    held = [r for _, r in answerable if r["abstained"]]
    return Summary(
        answerable=len(answerable),
        unanswerable=len(usable) - len(answerable),
        shown=len(shown),
        correct=sum(verdict(r) == "correct" for r in shown),
        partial=sum(verdict(r) == "partial" for r in shown),
        incorrect=sum(verdict(r) == "incorrect" for r in shown),
        held_correct=sum(verdict(r) == "correct" for r in held),
        shown_unanswerable=sum(not c["gold_spans"] and not r["abstained"] for c, r in usable),
        errors=sum(i in cases and bool(r.get("error")) for i, r in rows.items()),
    )


def share(k: int, n: int) -> str:
    low, high = stats.wilson(k, n)
    return f"{k}/{n} = {k / n:.1%} [{low:.1%}, {high:.1%}]" if n else "0/0"


def table(runs: Mapping[str, Summary]) -> str:
    head = (
        "| Run | Cases | Shown of answerable | Correct of shown | Incorrect of shown "
        "| Unanswerable shown | Wrong of returned | Held, judged correct |\n"
        "| --- | --- | --- | --- | --- | --- | --- | --- |"
    )
    lines = [
        f"| {name} | {s.answerable + s.unanswerable} | {share(s.shown, s.answerable)} | {share(s.correct, s.shown)} "
        f"| {share(s.incorrect, s.shown)} | {s.shown_unanswerable}/{s.unanswerable} | {share(s.wrong, s.returned)} "
        f"| {s.held_correct} |"
        for name, s in runs.items()
    ]
    return "\n".join([head, *lines])


def shown_correct(case: dict[str, Any], row: dict[str, Any]) -> bool:
    return not row["abstained"] and verdict(row) == "correct"


def shown_wrong(case: dict[str, Any], row: dict[str, Any]) -> bool:
    return not row["abstained"] and (not case["gold_spans"] or verdict(row) == "incorrect")


@dataclass(frozen=True)
class Paired:
    shared: int
    gains: int
    losses: int

    @property
    def p(self) -> float:
        return stats.sign_test(self.gains, self.losses)


def paired(
    cases: Mapping[str, dict[str, Any]],
    candidate: Mapping[str, dict[str, Any]],
    baseline: Mapping[str, dict[str, Any]],
    outcome: Callable[[dict[str, Any], dict[str, Any]], bool],
) -> Paired:
    shared = [
        i
        for i in cases
        if i in candidate and i in baseline and not candidate[i].get("error") and not baseline[i].get("error")
    ]
    pairs = [(outcome(cases[i], candidate[i]), outcome(cases[i], baseline[i])) for i in shared]
    return Paired(len(shared), sum(a and not b for a, b in pairs), sum(b and not a for a, b in pairs))


OUTCOMES = {"shown and correct": shown_correct, "shown and wrong": shown_wrong}


def report(cases: Mapping[str, dict[str, Any]], runs: Mapping[str, Mapping[str, dict[str, Any]]], baseline: str) -> str:
    lines = [
        table({name: summarize(cases, rows) for name, rows in runs.items()}),
        "",
        f"| Run against {baseline} | Paired cases | Outcome | Only run | Only baseline | McNemar p |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for name in (n for n in runs if n != baseline):
        for label, outcome in OUTCOMES.items():
            d = paired(cases, runs[name], runs[baseline], outcome)
            lines.append(f"| {name} | {d.shared} | {label} | {d.gains} | {d.losses} | {d.p:.3g} |")
    return "\n".join(lines)


def relabelled(audit: list[dict[str, Any]], eval_set: str) -> set[str]:
    return {str(a["case_id"]) for a in audit if a["eval_set"] == eval_set and a["answerable"]}


def overruled(
    runs: Mapping[str, Mapping[str, dict[str, Any]]], audit: list[dict[str, Any]], eval_set: str
) -> dict[str, dict[str, dict[str, Any]]]:
    fixes = {(a["run"], a["case_id"]): a for a in audit if a["eval_set"] == eval_set}
    return {
        name: {
            i: r | {"judge": {"verdict": fixes[name, i]["verdict"], "reason": fixes[name, i].get("note", "")}}
            if (name, i) in fixes
            else dict(r)
            for i, r in rows.items()
        }
        for name, rows in runs.items()
    }

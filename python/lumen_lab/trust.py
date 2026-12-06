import json
import unicodedata
from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab import correctness, stats
from lumen_lab.client import Lumen
from lumen_lab.shown import shown_answer

STAGES = (
    "embed_ms",
    "embed_queue_ms",
    "dense_ms",
    "keyword_ms",
    "fusion_ms",
    "rerank_ms",
    "rerank_queue_ms",
    "pack_ms",
    "first_token_ms",
    "generate_ms",
    "verify_ms",
    "verify_queue_ms",
    "plan_ms",
    "reader_ms",
    "total_ms",
    "engine_ms",
)
OPTIONS = {"stream": False, "verify": True, "provider": "mock"}
MIN_CLASS = 15
ARMS = ("slots", "reader", "complete", "staged", "symbols", "partial")


class FellBack(Exception):
    pass


def guarded(events: list[dict[str, Any]], options: Mapping[str, Any]) -> list[dict[str, Any]]:
    done = next((e for e in events if e["type"] == "done"), {})
    generator = str(done.get("generator", ""))
    if options.get("provider", "mock") != "mock" and generator.startswith("extractive"):
        raise FellBack(f"{options['provider']} fell back to {generator}; resume when its quota resets")
    return events


def complete(sentence: str) -> bool:
    s = sentence.rstrip()
    while s.endswith("]") and "[S" in s:
        s = s[: s.rfind("[S")].rstrip()
    if s.startswith("`") and s.endswith("`") and s.count("`") == 2:
        return len(s) > 2
    while s and (s[-1] in ")\"'*_" or unicodedata.category(s[-1]) == "Pf"):
        s = s[:-1]
    return bool(s) and s.endswith((".", "!", "?")) and s.count("`") % 2 == 0


def overlaps(span: Mapping[str, Any], gold: list[dict[str, Any]]) -> bool:
    return any(
        span["document_id"] == g["document_id"] and span["start"] < g["end"] and span["end"] > g["start"] for g in gold
    )


def cites_gold(claims: list[dict[str, Any]], gold: list[dict[str, Any]]) -> bool:
    return any(overlaps(ev, gold) for c in claims if c["verdict"] == "supported" for ev in c["evidence"])


def slot_rows(completeness: Mapping[str, Any]) -> list[dict[str, Any]]:
    return [
        {
            "kind": s["slot"]["kind"],
            "attribute": s["slot"]["attribute"],
            "in_evidence": s["in_evidence"],
            "in_answer": s["in_answer"],
            "by_reader": s.get("by_reader", False),
            "retried": s.get("retried", False),
        }
        for s in completeness.get("slots", [])
    ]


def row(set_name: str, case: dict[str, Any], events: list[dict[str, Any]]) -> dict[str, Any]:
    abstain = next((e for e in events if e["type"] == "abstain"), None)
    done = next((e for e in events if e["type"] == "done"), {})
    retrieval = next((e for e in events if e["type"] == "retrieval"), {})
    claims = [e for e in events if e["type"] == "claim_check"]
    supported = [c for c in claims if c["verdict"] == "supported"]
    gold = case.get("gold_spans") or []
    final = shown_answer(events)
    answered = final is not None and final.answered
    shown = final.text if final is not None and final.answered else ""
    gold_cited = answered and bool(gold) and cites_gold(claims, gold)
    question = retrieval.get("question") or {}
    slots = slot_rows(done.get("completeness") or {})
    reader = done.get("reader")
    status = (done.get("completeness") or {}).get("status")
    correct = answered and bool(gold) and correctness.correct(case, shown, gold_cited)
    timings = done.get("timings", {})
    if timings:
        timings = {**timings, "engine_ms": timings.get("total_ms", 0.0) - timings.get("generate_ms", 0.0)}
    return {
        "case_id": case["id"],
        "set": set_name,
        "kind": case.get("kind", "unanswerable"),
        "answerable": bool(gold),
        "split": case.get("tier", ""),
        "question": case["question"],
        "class": question.get("class"),
        "reason": "answered" if answered else (abstain["reason"] if abstain and final else "error"),
        "shown": shown,
        "claims": [
            {"verdict": c["verdict"], "status": c.get("status"), "score": c["score"], "sentence": c["sentence"]}
            for c in claims
        ],
        "cites_gold": gold_cited,
        "correct": correct,
        "answered": answered,
        "wrong": answered and not correct,
        "false_abstain": not answered if gold else None,
        "complete": status == "complete" if answered and status else None,
        "broken": answered and any(not complete(c["sentence"]) for c in supported),
        "dropped": len(done.get("dropped") or []) if answered else 0,
        "signals": retrieval.get("signals"),
        "confidence": done.get("confidence"),
        "coverage": done.get("coverage"),
        "relevance": done.get("relevance"),
        "support": done.get("support"),
        "completeness": status,
        "slots": slots,
        "missing_slots": [s["attribute"] for s in slots if not s["in_answer"]],
        "reader_margin": reader["margin"] if reader else None,
        "reader_span": reader["span"]["text"] if reader else None,
        "reader_cites_gold": reader is not None and bool(gold) and overlaps(reader["span"], gold),
        "timings": timings,
    }


def probe(
    client: Lumen,
    collection: str,
    set_name: str,
    cases: list[dict[str, Any]],
    out: Path,
    progress: Callable[[int, int], None] = lambda done, total: None,
    options: Mapping[str, Any] = OPTIONS,
) -> list[dict[str, Any]]:
    done: dict[str, dict[str, Any]] = {}
    if out.exists():
        for line in out.read_text(encoding="utf-8").splitlines():
            r = json.loads(line)
            done[r["case_id"]] = r
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("a", encoding="utf-8") as sink:
        for i, case in enumerate(cases):
            if case["id"] in done:
                continue
            body = {"collection": collection, "query": case["question"], **options}
            events = guarded(client.post("/v1/query", body), options)
            done[case["id"]] = row(set_name, case, events)
            sink.write(json.dumps(done[case["id"]], ensure_ascii=False) + "\n")
            progress(i + 1, len(cases))
    return [done[c["id"]] for c in cases]


def summary(rows: list[dict[str, Any]]) -> dict[str, Any]:
    answerable = [r for r in rows if r["answerable"]]
    unanswerable = [r for r in rows if not r["answerable"]]
    answered = [r for r in answerable if r["reason"] == "answered"]
    out: dict[str, Any] = {
        "answerable": len(answerable),
        "answered": len(answered),
        "false_abstain": 1 - len(answered) / len(answerable) if answerable else None,
        "cites_gold": sum(r["cites_gold"] for r in answered) / len(answered) if answered else None,
        "unanswerable": len(unanswerable),
        "unanswerable_answered": sum(r["reason"] == "answered" for r in unanswerable),
        "broken": sum(r["broken"] for r in rows),
        **correctness.wrong_rate([{**r, "correct": r.get("correct", False)} for r in rows]),
    }
    for stage in STAGES:
        values = [r["timings"].get(stage, 0.0) for r in rows if r["timings"]]
        if values:
            out[f"{stage}_p50"] = float(np.percentile(values, 50))
            out[f"{stage}_p95"] = float(np.percentile(values, 95))
    return out


def table(groups: dict[str, list[dict[str, Any]]]) -> str:
    head = (
        "Set",
        "Answered",
        "False abstains",
        "Citing gold",
        "Wrong answers",
        "Unanswerable answered",
        "Broken",
        "Engine p50/p95 ms",
        "Total p50/p95 ms",
    )
    lines = ["| " + " | ".join(head) + " |", "|" + " --- |" * len(head)]
    for name, rows in groups.items():
        s = summary(rows)
        fa = f"{s['false_abstain']:.1%}" if s["false_abstain"] is not None else "-"
        gold = f"{s['cites_gold']:.1%}" if s["cites_gold"] is not None else "-"
        wrong = f"{s['wrong_rate']:.1%}" if s["wrong_rate"] is not None else "-"
        lines.append(
            f"| {name} | {s['answered']}/{s['answerable']} | {fa} | {gold} | {wrong} | "
            f"{s['unanswerable_answered']}/{s['unanswerable']} | {s['broken']} | "
            f"{s.get('engine_ms_p50', 0):.0f}/{s.get('engine_ms_p95', 0):.0f} | "
            f"{s.get('total_ms_p50', 0):.0f}/{s.get('total_ms_p95', 0):.0f} |"
        )
    return "\n".join(lines)


def strata(rows: list[dict[str, Any]]) -> dict[str, list[dict[str, Any]]]:
    out: dict[str, list[dict[str, Any]]] = {}
    for r in rows:
        out.setdefault(r.get("class") or "unclassified", []).append(r)
    return dict(sorted(out.items()))


def calibration(rows: list[dict[str, Any]], min_class: int = MIN_CLASS) -> str:
    answered = [r for r in rows if r["answered"] and r["answerable"] and r.get("confidence") is not None]
    classes = strata(answered)
    small = [name for name, members in classes.items() if len(members) < min_class]
    groups = {name: members for name, members in classes.items() if name not in small}
    if small:
        groups[f"pooled ({', '.join(small)})"] = [r for name in small for r in classes[name]]
    groups["all"] = answered
    head = ("Class", "Answered", "Correct", "Mean confidence", "ECE", "Brier")
    lines = ["| " + " | ".join(head) + " |", "|" + " --- |" * len(head)]
    for name, members in groups.items():
        s = stats.scores([r["confidence"] for r in members], [bool(r["correct"]) for r in members])
        correct = sum(bool(r["correct"]) for r in members) / len(members) if members else float("nan")
        mean = float(np.mean([r["confidence"] for r in members])) if members else float("nan")
        lines.append(f"| {name} | {s.n} | {correct:.1%} | {mean:.3f} | {s.ece:.3f} | {s.brier:.3f} |")
    return "\n".join(lines)

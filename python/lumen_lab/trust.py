import json
import unicodedata
from collections.abc import Callable
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab import holdout
from lumen_lab.client import Lumen

STAGES = (
    "embed_ms",
    "dense_ms",
    "keyword_ms",
    "fusion_ms",
    "rerank_ms",
    "pack_ms",
    "generate_ms",
    "verify_ms",
    "total_ms",
)
OPTIONS = {"stream": False, "verify": True, "provider": "mock"}


def complete(sentence: str) -> bool:
    s = sentence.rstrip()
    while s.endswith("]") and "[S" in s:
        s = s[: s.rfind("[S")].rstrip()
    if s.startswith("`") and s.endswith("`") and s.count("`") == 2:
        return len(s) > 2
    while s and (s[-1] in ")\"'*_" or unicodedata.category(s[-1]) == "Pf"):
        s = s[:-1]
    return bool(s) and s.endswith((".", "!", "?")) and s.count("`") % 2 == 0


def cites_gold(claims: list[dict[str, Any]], gold: list[dict[str, Any]]) -> bool:
    return any(
        ev["document_id"] == g["document_id"] and ev["start"] < g["end"] and ev["end"] > g["start"]
        for c in claims
        if c["verdict"] == "supported"
        for ev in c["evidence"]
        for g in gold
    )


def row(set_name: str, case: dict[str, Any], events: list[dict[str, Any]]) -> dict[str, Any]:
    abstain = next((e for e in events if e["type"] == "abstain"), None)
    done = next((e for e in events if e["type"] == "done"), {})
    retrieval = next((e for e in events if e["type"] == "retrieval"), {})
    claims = [e for e in events if e["type"] == "claim_check"]
    supported = [c for c in claims if c["verdict"] == "supported"]
    gold = case.get("gold_spans") or []
    answered = abstain is None and bool(done)
    return {
        "case_id": case["id"],
        "set": set_name,
        "kind": case.get("kind", "unanswerable"),
        "answerable": bool(gold),
        "split": holdout.split(case),
        "reason": "answered" if answered else (abstain["reason"] if abstain else "error"),
        "shown": (done.get("verified_answer") or done.get("answer", "")) if answered else "",
        "claims": [{"verdict": c["verdict"], "score": c["score"], "sentence": c["sentence"]} for c in claims],
        "cites_gold": answered and bool(gold) and cites_gold(claims, gold),
        "broken": answered and any(not complete(c["sentence"]) for c in supported),
        "signals": retrieval.get("signals"),
        "confidence": done.get("confidence"),
        "coverage": done.get("coverage"),
        "timings": done.get("timings", {}),
    }


def probe(
    client: Lumen,
    collection: str,
    set_name: str,
    cases: list[dict[str, Any]],
    out: Path,
    progress: Callable[[int, int], None] = lambda done, total: None,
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
            events = client.post("/v1/query", {"collection": collection, "query": case["question"], **OPTIONS})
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
    }
    for stage in STAGES:
        values = [r["timings"].get(stage, 0.0) for r in rows if r["timings"]]
        if values:
            out[f"{stage}_p50"] = float(np.percentile(values, 50))
            out[f"{stage}_p95"] = float(np.percentile(values, 95))
    return out


def table(groups: dict[str, list[dict[str, Any]]]) -> str:
    head = ("Set", "Answered", "False abstains", "Citing gold", "Unanswerable answered", "Broken", "p50 ms", "p95 ms")
    lines = ["| " + " | ".join(head) + " |", "|" + " --- |" * len(head)]
    for name, rows in groups.items():
        s = summary(rows)
        fa = f"{s['false_abstain']:.1%}" if s["false_abstain"] is not None else "-"
        gold = f"{s['cites_gold']:.1%}" if s["cites_gold"] is not None else "-"
        lines.append(
            f"| {name} | {s['answered']}/{s['answerable']} | {fa} | {gold} | "
            f"{s['unanswerable_answered']}/{s['unanswerable']} | {s['broken']} | "
            f"{s.get('total_ms_p50', 0):.0f} | {s.get('total_ms_p95', 0):.0f} |"
        )
    return "\n".join(lines)

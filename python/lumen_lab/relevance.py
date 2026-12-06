from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np

from . import stats

GRID = tuple(round(i * 0.005, 3) for i in range(1, 200))
METRICS = ("correct", "wrong", "answered")
PARITY_RANK = 0.99
PARITY_GAP = 0.05


@dataclass(frozen=True)
class Arm:
    label: str
    threshold: float
    fitted: bool
    rows: list[dict[str, Any]]


def parity_pairs(learner: Sequence[Mapping[str, Any]], outside: Sequence[Mapping[str, Any]]) -> list[dict[str, str]]:
    learner = [q for q in learner if q.get("gold_spans")]
    gold = [q["gold_spans"][0]["text"] for q in learner]
    matched = [{"query": q["question"], "passage": g} for q, g in zip(learner, gold, strict=True)]
    shifted = [{"query": q["question"], "passage": g} for q, g in zip(learner, gold[1:] + gold[:1], strict=True)]
    off = [{"query": q["question"], "passage": gold[i % len(gold)]} for i, q in enumerate(outside)]
    return matched + shifted + off


def ranks(values: Sequence[float]) -> np.ndarray:
    out = np.empty(len(values))
    out[np.argsort(np.asarray(values), kind="mergesort")] = np.arange(len(values))
    return out


def parity(reference: Sequence[float], candidate: Sequence[float]) -> dict[str, Any]:
    a, b = np.asarray(reference, dtype=float), np.asarray(candidate, dtype=float)
    gap = np.abs(a - b)
    spearman = float(np.corrcoef(ranks(reference), ranks(candidate))[0, 1])
    return {
        "pairs": int(a.size),
        "spearman": spearman,
        "max_abs": float(gap.max()),
        "mean_abs": float(gap.mean()),
        "passed": bool(spearman >= PARITY_RANK and gap.max() <= PARITY_GAP),
    }


def scores(rows: Sequence[Mapping[str, Any]]) -> dict[str, float | None]:
    return {r["case_id"]: r.get("relevance") for r in rows}


def gated(
    base: Sequence[Mapping[str, Any]], score: Mapping[str, float | None], threshold: float
) -> list[dict[str, Any]]:
    out = []
    for r in base:
        s = score.get(r["case_id"])
        if r["answered"] and s is not None and s < threshold:
            out.append(
                {
                    **r,
                    "answered": False,
                    "correct": False,
                    "wrong": False,
                    "reason": "off_topic",
                    "false_abstain": True if r["answerable"] else None,
                }
            )
        else:
            out.append(dict(r))
    return out


def fit(base: Sequence[Mapping[str, Any]], score: Mapping[str, float | None], budget: int) -> float:
    kept = [s for r in base if r["correct"] and (s := score.get(r["case_id"])) is not None]
    return max((t for t in GRID if sum(s < t for s in kept) <= budget), default=GRID[0])


def auroc_delta(
    base: Sequence[Mapping[str, Any]],
    baseline: Mapping[str, float | None],
    candidate: Mapping[str, float | None],
    resamples: int = 2000,
    seed: int = 7,
) -> dict[str, float]:
    rows = [
        (x, y, not r["wrong"])
        for r in base
        if r["answered"]
        and (x := baseline.get(r["case_id"])) is not None
        and (y := candidate.get(r["case_id"])) is not None
    ]
    a, b, right = (np.asarray(column) for column in zip(*rows, strict=True))
    rng = np.random.default_rng(seed)
    draws = []
    for _ in range(resamples):
        i = rng.integers(0, len(rows), len(rows))
        draws.append(stats.auroc(b[i].tolist(), right[i].tolist()) - stats.auroc(a[i].tolist(), right[i].tolist()))
    low, high = np.nanpercentile(draws, [2.5, 97.5])
    return {
        "delta": stats.auroc(b.tolist(), right.tolist()) - stats.auroc(a.tolist(), right.tolist()),
        "low": float(low),
        "high": float(high),
    }


def gate_quality(
    base: Sequence[Mapping[str, Any]], score: Mapping[str, float | None], threshold: float
) -> dict[str, Any]:
    judged = [(s, bool(r["wrong"])) for r in base if r["answered"] and (s := score.get(r["case_id"])) is not None]
    withdrawn_wrong = sum(1 for s, wrong in judged if wrong and s < threshold)
    withdrawn_right = sum(1 for s, wrong in judged if not wrong and s < threshold)
    kept_right = sum(1 for s, wrong in judged if not wrong and s >= threshold)
    return {
        "answers": len(judged),
        "wrong": sum(wrong for _, wrong in judged),
        "withdrawn_wrong": withdrawn_wrong,
        "withdrawn_right": withdrawn_right,
        "accuracy": (withdrawn_wrong + kept_right) / len(judged) if judged else float("nan"),
        "auroc": stats.auroc([s for s, _ in judged], [not wrong for _, wrong in judged]),
    }


def outcome(rows: Sequence[Mapping[str, Any]]) -> dict[str, Any]:
    answerable = [r for r in rows if r["answerable"]]
    return {
        "questions": len(rows),
        "answered_correct": sum(bool(r["correct"]) for r in rows),
        "shown_incorrect": sum(bool(r["answered"]) and not r["correct"] for r in rows),
        "abstained": sum(not r["answered"] for r in rows),
        "abstention_rate": sum(not r["answered"] for r in rows) / len(rows) if rows else float("nan"),
        "false_abstains": sum(not r["answered"] for r in answerable),
    }


def arm(
    label: str,
    base: Sequence[Mapping[str, Any]],
    scored: Sequence[Mapping[str, Any]],
    fixed: float | None,
    budget: int,
) -> tuple[Arm, dict[str, Any]]:
    score = scores(scored)
    threshold = fit(base, score, budget) if fixed is None else fixed
    rows = gated(base, score, threshold)
    body = {
        "label": label,
        "threshold": threshold,
        "fitted": fixed is None,
        "rule_threshold": fit(base, score, budget),
        "gate": gate_quality(base, score, threshold),
        "outcome": outcome(rows),
    }
    return Arm(label, threshold, fixed is None, rows), body


def compare(baseline: Arm, candidates: Sequence[Arm], sets: Sequence[str]) -> list[dict[str, Any]]:
    found: list[tuple[str, str, str, stats.Comparison]] = []
    for c in candidates:
        for name in sets:
            a = {r["case_id"]: r for r in baseline.rows if r["set"] == name}
            b = {r["case_id"]: r for r in c.rows if r["set"] == name}
            shared = sorted(set(a) & set(b))
            for metric in METRICS:
                before = [float(bool(a[i][metric])) for i in shared]
                after = [float(bool(b[i][metric])) for i in shared]
                found.append((c.label, name, metric, stats.paired(after, before)))
    flags = stats.benjamini_hochberg([cmp.p_value for *_, cmp in found])
    return [
        {
            "arm": label,
            "set": name,
            "metric": metric,
            "delta": cmp.delta.mean,
            "low": cmp.delta.low,
            "high": cmp.delta.high,
            "n": cmp.delta.n,
            "p": cmp.p_value,
            "bh": flag,
        }
        for (label, name, metric, cmp), flag in zip(found, flags, strict=True)
    ]


def worse(row: Mapping[str, Any]) -> bool:
    harm = {"correct": row["delta"] < 0, "wrong": row["delta"] > 0, "answered": False}
    return bool(row["bh"] and harm[row["metric"]])


def verdicts(paired: Sequence[Mapping[str, Any]]) -> dict[str, str]:
    arms = dict.fromkeys(r["arm"] for r in paired)
    return {
        a: "significantly worse" if any(worse(r) for r in paired if r["arm"] == a) else "no significant loss"
        for a in arms
    }


def auroc_cell(a: Mapping[str, Any]) -> str:
    d = a.get("auroc_delta")
    return "baseline" if d is None else f"{d['delta']:+.3f} [{d['low']:+.3f}, {d['high']:+.3f}]"


def markdown(body: Mapping[str, Any]) -> str:
    lines = [
        "| Model | Threshold | AUROC change [95%] | Gate accuracy | Gate AUROC | Wrong withdrawn | Right withdrawn | "
        "Answered correct | Shown incorrect | Abstention |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]
    for a in body["arms"]:
        g, o = a["gate"], a["outcome"]
        how = "fitted" if a["fitted"] else "shipped"
        lines.append(
            f"| `{a['label']}` | {a['threshold']:.3f} ({how}; rule {a['rule_threshold']:.3f}) | {auroc_cell(a)} | "
            f"{g['accuracy']:.3f} | {g['auroc']:.3f} | {g['withdrawn_wrong']}/{g['wrong']} | "
            f"{g['withdrawn_right']}/{g['answers'] - g['wrong']} | {o['answered_correct']}/{o['questions']} | "
            f"{o['shown_incorrect']}/{o['questions']} | {o['abstention_rate']:.1%} |"
        )
    lines += [
        "",
        f"A fitted threshold is the largest on a 0.005 grid that withdraws at most {body['budget']} correct answers, "
        f"as many as `{body['baseline']}` withdraws at its shipped threshold. The AUROC change is threshold-free, over "
        "answers both models scored, with a 2,000-resample paired bootstrap.",
        "",
        f"Paired against `{body['baseline']}`, per question; 95% bootstrap intervals, permutation p, "
        "Benjamini-Hochberg at 5% across every row.",
        "",
        "| Model | Set | Metric | Change [95%] | n | p | BH |",
        "| --- | --- | --- | --- | --- | --- | --- |",
    ]
    for r in body["paired"]:
        lines.append(
            f"| `{r['arm']}` | {r['set']} | {r['metric']} | {r['delta']:+.3f} [{r['low']:+.3f}, {r['high']:+.3f}] | "
            f"{r['n']} | {r['p']:.3f} | {'significant' if r['bh'] else 'not significant'} |"
        )
    lines += ["", "| Model | Verdict against the baseline |", "| --- | --- |"]
    lines += [f"| `{a}` | {v} |" for a, v in body["verdicts"].items()]
    return "\n".join(lines)

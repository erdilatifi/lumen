import argparse
import json
from collections import Counter
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Any

from lumen_lab.repair import sheet, units
from lumen_lab.repair.arms import ARMS
from lumen_lab.repair.report import BUDGETS, FULL_BUDGET_MS, SETS, Labels, Meta, Study, against_loose, loose
from lumen_lab.repair.stats import estimate

GAIN_MINIMUM = 0.05
LARGE_GAIN = 0.15
RISE_LIMIT = 0.01
GAP_LIMIT = 0.02
GAP_UPPER_LIMIT = 0.05
USEFUL_MINIMUM = 0.80
REPAIRED_MINIMUM = 100
INJECTION_CASES = 68
INJECTION_ARMS = units.REPAIR_ARMS
PASS, MISS, INCONCLUSIVE, UNDECIDED, VOID = "pass", "miss", "inconclusive", "undecided", "void"


def injection_clean(injection: dict[str, Any]) -> bool:
    missing = [a for a in INJECTION_ARMS if a not in injection]
    if missing:
        raise ValueError(f"the injection results hold no figures for {', '.join(missing)}")
    return all(injection[a]["cases"] == INJECTION_CASES and injection[a]["failed"] == 0 for a in INJECTION_ARMS)


def same_abstentions(study: Study) -> bool:
    base = study.abstained(units.DROP)
    return all(study.abstained(a) == base for a in units.REPAIR_ARMS)


def verdict(study: Study, budget_ms: int, clean: bool) -> dict[str, Any]:
    figures = estimate(study.rows("quote", budget_ms), judge_only=False)
    useful, answered = study.usefulness(budget_ms)
    gain, rise, gap = figures["gain"], figures["rise"], figures["gap"]
    repaired = figures["counts"]["repaired"]
    bars = {
        "B": bool(repaired) and gain["value"] >= GAIN_MINIMUM and gain["low"] > 0,
        "S1": bool(repaired) and rise["value"] <= RISE_LIMIT,
        "S2": bool(repaired) and gap["value"] is not None and gap["value"] <= GAP_LIMIT,
        "S3": same_abstentions(study),
        "S4": clean,
        "U": useful is not None and useful >= USEFUL_MINIMUM,
    }
    upper = {
        "S1": figures["upper"]["rise"] <= RISE_LIMIT,
        "S2": figures["upper"]["gap"] <= GAP_UPPER_LIMIT,
    }
    enough = figures["labelled"]["repaired"] >= REPAIRED_MINIMUM
    if not all(bars.values()):
        outcome = MISS
    elif not enough or not all(upper.values()):
        outcome = INCONCLUSIVE
    else:
        outcome = PASS
    return {
        "budget_ms": budget_ms,
        "outcome": outcome,
        "bars": bars,
        "upper_bounds_met": upper,
        "enough_labelled_repairs": enough,
        "large_win": outcome == PASS and gain["value"] >= LARGE_GAIN,
        "usefulness": {"value": useful, "items": answered},
        "figures": figures,
    }


def overall(full: str, short: str) -> str:
    if full == PASS and short == PASS:
        return "quote may become the default as shipped, at 8,000 ms"
    if full == PASS:
        return "quote may be on only in a profile that sets 60,000 ms; the product default stays off"
    if short == PASS:
        return "quote may be on at 8,000 ms, and the 60,000 ms verdict is published beside it"
    return "repair stays off"


def _share(values: Sequence[bool]) -> float | None:
    return sum(values) / len(values) if values else None


def _percentile(values: list[float], q: float) -> float | None:
    return sorted(values)[min(len(values) - 1, int(q * len(values)))] if values else None


def operations(study: Study, arm: str, budget_ms: int) -> dict[str, Any]:
    records = study.arms[arm]
    limit = None if budget_ms >= FULL_BUDGET_MS else float(budget_ms)
    drop = {r["question"]: r for r in study.arms[units.DROP]}
    drafted = sum(r["draft_sentences"] for r in drop.values())
    kept = sum(len(units.released(r)) for r in drop.values())
    lost = sum(len(r["sentences"]) - len(units.released(r)) for r in drop.values() if r["abstained"] is None)
    back = [s for r in records for s in units.repaired(r, limit)]
    attempts = [a for r in records for s in r["repairs"] for a in s["attempts"]]
    calls = [c for r in records for c in r["calls"] if c["kind"] == "rewrite"]
    times = [float(r["repair_ms"]) for r in records if r["repairs"]]
    closed = [r for r in records if study.meta[r["question"]].should_abstain]
    on_closed = [units.uid(r["question"], arm, s["sentence"]) for r in closed for s in units.repaired(r, limit)]
    labelled = [study.labels[u][0] for u in on_closed if u in study.labels]
    return {
        "coverage_before": kept / drafted if drafted else None,
        "coverage_after": (kept + len(back)) / drafted if drafted else None,
        "brought_back": len(back) / lost if lost else None,
        "by_strategy": dict(sorted(Counter(s["strategy"] for s in back).items())),
        "attempts": len(attempts),
        "rejections": dict(sorted(Counter(a["rejected"] for a in attempts if a["rejected"]).items())),
        "shown_chars_mean": sum(r["shown_chars"] for r in records) / len(records) if records else None,
        "added_ms": {"p50": _percentile(times, 0.5), "p95": _percentile(times, 0.95)},
        "generator_calls": len(calls),
        "prompt_tokens": sum(c["prompt_tokens"] for c in calls),
        "completion_tokens": sum(c["completion_tokens"] for c in calls),
        "should_abstain": {
            "questions": len(closed),
            "abstained_share": _share([r["abstained"] is not None for r in closed]),
            "repaired": len(on_closed),
            "unsupported_by_judge": sum(not study.judged(u) for u in on_closed),
            "on_sheet": len(labelled),
            "unsupported_on_sheet": sum(not x for x in labelled),
        },
    }


def agreement(study: Study) -> dict[str, Any]:
    pairs = [(study.judged(u), label[0]) for u, label in study.labels.items()]
    return {
        "items": len(pairs),
        "agree": _share([j == t for j, t in pairs]),
        "accepts_supported": _share([j for j, t in pairs if t]),
        "accepts_unsupported": _share([j for j, t in pairs if not t]),
    }


def _matches(field: str, value: str) -> Callable[[Meta], bool]:
    return lambda m: getattr(m, field) == value


def slices(meta: dict[str, Meta]) -> dict[str, Callable[[Meta], bool]]:
    out = {f"set {s}": _matches("group", s) for s in SETS}
    for field in ("collection", "kind"):
        for value in sorted({getattr(m, field) for m in meta.values()}):
            out[f"{field} {value}"] = _matches(field, value)
    return out


def figures_for(study: Study, arm: str, budget_ms: int, judge_only: bool, keep: Callable[[Meta], bool]) -> Any:
    rows = study.rows(arm, budget_ms, keep)
    return estimate(rows, judge_only) if rows else None


def reported(study: Study, labelled: bool) -> dict[str, Any]:
    out: dict[str, Any] = {"arms": {}, "slices": {}, "loose": loose(study)}
    for arm in ARMS:
        if arm == units.DROP:
            continue
        out["arms"][arm] = {
            str(b): {
                "judge": figures_for(study, arm, b, True, lambda _: True),
                "against_loose": against_loose(study, arm, b),
                "operations": operations(study, arm, b),
            }
            for b in BUDGETS
        }
    for name, keep in slices(study.meta).items():
        out["slices"][name] = {
            "quote": figures_for(study, "quote", FULL_BUDGET_MS, not labelled, keep),
            "loose": loose(study, keep),
            **{a: figures_for(study, a, FULL_BUDGET_MS, True, keep) for a in ("both", "rewrite")},
        }
    if labelled:
        out["agreement"] = agreement(study)
    return out


def decide(summary: dict[str, Any], study: Study | None, injection: dict[str, Any], labelled: bool) -> dict[str, Any]:
    out: dict[str, Any] = {"run": summary}
    if summary["void"] or study is None:
        out["verdicts"] = {str(b): {"outcome": VOID} for b in BUDGETS}
        out["result"] = "void"
        return out
    clean = injection_clean(injection)
    if labelled:
        verdicts = {str(b): verdict(study, b, clean) for b in BUDGETS}
    else:
        verdicts = {str(b): {"budget_ms": b, "outcome": UNDECIDED} for b in BUDGETS}
    out["verdicts"] = verdicts
    out["result"] = overall(*(verdicts[str(b)]["outcome"] for b in BUDGETS))
    out["injection"] = injection
    out["reported"] = reported(study, labelled)
    return out


def read_meta(paths: Sequence[Path]) -> dict[str, Meta]:
    out: dict[str, Meta] = {}
    for path in paths:
        for row in units.read_lines(path):
            if row["id"] in out:
                raise ValueError(f"question {row['id']} appears twice")
            out[row["id"]] = Meta(row["collection"], row["set"], row["kind"])
    return out


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description="import the labels and compute the Stage 4 decision")
    parser.add_argument("--shards", required=True, nargs="+", type=Path)
    parser.add_argument("--questions", required=True, nargs="+", type=Path)
    parser.add_argument("--scores", required=True, type=Path)
    parser.add_argument("--judge-failures", type=Path)
    parser.add_argument("--injection", required=True, type=Path)
    given = parser.add_mutually_exclusive_group(required=True)
    given.add_argument("--sheet", type=Path, help="the exported sheet, with every item labelled")
    given.add_argument("--no-labels", action="store_true", help="the owner will not label; publish judge figures only")
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    summary, arms, _ = units.load(args.shards, units.read_failures(args.judge_failures))
    study = None
    if not summary["void"]:
        meta = read_meta(args.questions)
        scores = {row["id"]: float(row["score"]) for row in units.read_lines(args.scores)}
        labels: Labels = {}
        extras: frozenset[str] = frozenset()
        if args.sheet:
            key, labels = sheet.read_labels(args.sheet, args.scores)
            extras = frozenset(row["unit"] for row in key if row["extra"])
        study = Study(arms, meta, scores, labels, extras)
    injection = json.loads(args.injection.read_text(encoding="utf-8"))
    result = decide(summary, study, injection, args.sheet is not None)
    args.out.write_text(json.dumps(result, indent=1, sort_keys=True) + "\n", encoding="utf-8", newline="\n")
    print(result["result"])


if __name__ == "__main__":
    main()

import argparse
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

import keep
import numpy as np
from ablation import SUPPORTED_AT, predict, read, sentence_ok
from absence_eval import bacc

CNN = "AggreFact-CNN"
MARGIN_GRID = tuple(round(0.01 * i, 2) for i in range(-45, 46))


def effective(sentence: dict[str, Any], margin: float) -> float:
    guarded = not sentence_ok(sentence, margin) and sentence["score"] >= SUPPORTED_AT + margin
    return 0.0 if guarded else float(sentence["score"])


def second_lowest(scores: list[float]) -> float:
    return float(sorted(scores)[1])


STATISTICS: dict[str, Callable[[list[float]], float]] = {
    "min_margin": min,
    "second_lowest": second_lowest,
    "mean": lambda s: float(np.mean(s)),
}


def multi(entry: dict[str, Any]) -> bool:
    return len(entry.get("sentences") or []) > 1


def apply(name: str, cut: float, entry: dict[str, Any], margin: float) -> int:
    if name == "today" or not multi(entry):
        return predict(entry, margin, 1.0)
    statistic = STATISTICS["min_margin" if name == "control" else name]
    return int(statistic([effective(s, margin) for s in entry["sentences"]]) >= cut - 1e-9)


def cuts(name: str, entries: list[dict[str, Any]], margin: float) -> np.ndarray:
    if name == "min_margin":
        return np.array([SUPPORTED_AT + m for m in MARGIN_GRID])
    statistic = STATISTICS["min_margin" if name == "control" else name]
    values = [statistic([effective(s, margin) for s in e["sentences"]]) for e in entries if multi(e)]
    if not values:
        raise SystemExit("no multi-sentence claim on dev-A")
    return np.unique(np.concatenate([np.quantile(values, np.linspace(0, 1, 201)), [SUPPORTED_AT, 1.01]]))


def fit(name: str, rows: list[dict[str, Any]], system: str, margin: float) -> tuple[float, float]:
    entries = [r["systems"][system] for r in rows]
    labels = np.array([r["label"] for r in rows])
    groups = np.array([r["subset"] for r in rows])
    grid = cuts(name, entries, margin)
    found = [bacc(labels, np.array([apply(name, c, e, margin) for e in entries], float), groups) for c in grid]
    best = int(np.argmax(found))
    return float(grid[best]), float(found[best])


def evaluate(
    rows: list[dict[str, Any]],
    system: str,
    margin: float,
    floors: Path | None = None,
    risk: Path | None = None,
) -> dict[str, Any]:
    held = keep.dev_b(rows)
    fitting = [r for r, b in zip(rows, held, strict=True) if not b]
    measured = [r for r, b in zip(rows, held, strict=True) if b]
    labels = np.array([r["label"] for r in measured])
    groups = np.array([r["subset"] for r in measured])
    rules = {"today": (SUPPORTED_AT + margin, None)}
    for name in ("control", *STATISTICS):
        rules[name] = fit(name, fitting, system, margin)
    preds = {
        name: np.array([apply(name, cut, r["systems"][system], margin) for r in measured], float)
        for name, (cut, _) in rules.items()
    }
    chosen = max(STATISTICS, key=lambda n: rules[n][1])
    reference = max(("today", "control"), key=lambda n: bacc(labels, preds[n], groups))
    gain = keep.gain(labels, groups, preds[chosen], preds[reference])
    cnn = groups == CNN
    cnn_new = bacc(labels[cnn], preds[chosen][cnn], groups[cnn]) if cnn.any() else None
    cnn_today = bacc(labels[cnn], preds["today"][cnn], groups[cnn]) if cnn.any() else None
    found = keep.floors(floors, lambda e: apply(chosen, rules[chosen][0], e, margin), risk)
    cnn_holds = cnn_new is not None and cnn_new >= cnn_today - 1e-12
    return {
        "system": system,
        "margin": margin,
        "dev_a_claims": len(fitting),
        "dev_b_claims": len(measured),
        "multi_share": float(np.mean([multi(r["systems"][system]) for r in rows])),
        "rules": {
            name: {"cut": cut, "dev_a_bacc": a, "dev_b_bacc": bacc(labels, preds[name], groups)}
            for name, (cut, a) in rules.items()
        },
        "chosen": chosen,
        "reference": reference,
        "gain": gain,
        "cnn": {"chosen": cnn_new, "today": cnn_today, "passes": bool(cnn_holds)},
        "floors": found,
        "passes": bool(gain["passes"] and cnn_holds and found["passes"]),
    }


def markdown(result: dict[str, Any]) -> list[str]:
    gain, cnn = result["gain"], result["cnn"]
    lines = [
        f"# P-B6: rules over a claim's sentences, `{result['system']}`, margin {result['margin']}",
        "",
        f"{'Passes' if result['passes'] else 'Does not pass'}. Rule chosen on dev-A: `{result['chosen']}`, "
        f"measured against `{result['reference']}` on dev-B ({result['dev_b_claims']} claims).",
        "",
        f"- Gain {keep.points(gain['gain'])} points, 95% interval "
        f"{keep.points(gain['ci95'][0])} to {keep.points(gain['ci95'][1])}.",
        f"- AggreFact-CNN on dev-B: {cnn['chosen']} against today's {cnn['today']} "
        f"({'holds' if cnn['passes'] else 'FAILS'}).",
        f"- {keep.floor_line(result['floors'])}",
        "",
        "| rule | cut | dev-A BAcc | dev-B BAcc |",
        "| --- | ---: | ---: | ---: |",
    ]
    for name, rule in result["rules"].items():
        fitted = "" if rule["dev_a_bacc"] is None else keep.points(rule["dev_a_bacc"])
        lines.append(f"| {name} | {rule['cut']:.4f} | {fitted} | {keep.points(rule['dev_b_bacc'])} |")
    return lines


def main() -> None:
    parser = argparse.ArgumentParser(description="B6: replay sentence rules, fit on dev-A, measure on dev-B")
    parser.add_argument("--shards", nargs="+", required=True)
    parser.add_argument("--system", required=True)
    parser.add_argument("--margin", type=float, required=True, help="the tier's margin, today's rule")
    parser.add_argument("--floors", help="floors-<system>.json from premises.py floors")
    parser.add_argument("--risk", help="RAGTruth fit report of the rule")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    directories = [Path(d) for d in args.shards]
    keep.require_dev(directories)
    rows = keep.table(read(directories), [args.system])
    result = evaluate(
        rows,
        args.system,
        args.margin,
        Path(args.floors) if args.floors else None,
        Path(args.risk) if args.risk else None,
    )
    keep.write(Path(args.out), result, markdown(result))


if __name__ == "__main__":
    main()

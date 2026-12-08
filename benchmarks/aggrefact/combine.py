import argparse
import json
import math
import sys
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

from ablation import read
from absence_eval import bacc
from infoaudit import (
    ADMIT_BITS,
    audit_signal,
    auroc,
    balanced_weights,
    binary_entropy,
    bins,
    fano_error,
    resamples,
    table,
)

SIGNS = {
    "score": 1,
    "novel_number": -1,
    "novel_name": -1,
    "novel_mass": -1,
    "atom_score": 1,
    "cover_score": 1,
    "spread": -1,
    "mean_sentence": 1,
    "log_sentences": -1,
    "flag_number": -1,
    "flag_negation": -1,
    "flag_entity": -1,
}
PENALTIES = (0.001, 0.01, 0.1, 1.0)
FOLDS = 5
SEED = 0
RESAMPLES = 1000
AUROC_GAIN = 0.01
SUBSET_LOSS = 0.02


def inputs(entry: dict[str, Any]) -> dict[str, float]:
    sentences = entry.get("sentences") or []
    evidence = [v for s in sentences for v in s.get("evidence_scores", [])]
    reasons = {r for s in sentences for r in s.get("reasons", [])}
    signals = entry["signals"]
    score = float(entry["score"])
    return {
        "score": score,
        **{
            k: float(signals[k])
            for k in (
                "novel_number",
                "novel_name",
                "novel_mass",
                "atom_score",
                "cover_score",
            )
        },
        "spread": float(max(evidence) - min(evidence)) if evidence else 0.0,
        "mean_sentence": float(np.mean([s["score"] for s in sentences])) if sentences else score,
        "log_sentences": math.log(max(len(sentences), 1)),
        "flag_number": float("number_mismatch" in reasons),
        "flag_negation": float("negation_mismatch" in reasons),
        "flag_entity": float("entity_mismatch" in reasons),
    }


def rows_of(subsets: dict[str, dict[int, dict[str, Any]]], system: str) -> dict[str, np.ndarray]:
    names, labels, preds, indexes, values = [], [], [], [], []
    for subset, by_index in sorted(subsets.items()):
        for index, record in sorted(by_index.items()):
            entry = record["systems"].get(system)
            if not entry or entry.get("error") or entry.get("score") is None:
                continue
            names.append(subset)
            labels.append(int(record["label"]))
            preds.append(int(entry["pred"]))
            indexes.append(int(index))
            values.append(inputs(entry))
    return {
        "subset": np.array(names),
        "label": np.array(labels),
        "pred": np.array(preds),
        "index": np.array(indexes),
        **{k: np.array([v[k] for v in values]) for k in SIGNS},
    }


def logistic(x: np.ndarray, y: np.ndarray, weights: np.ndarray, penalty: float) -> np.ndarray:
    ridge = penalty * weights.sum() * np.diag([0.0] + [1.0] * (x.shape[1] - 1))
    beta = np.zeros(x.shape[1])
    for _ in range(100):
        p = 1 / (1 + np.exp(-np.clip(x @ beta, -30, 30)))
        gradient = x.T @ (weights * (p - y)) + ridge @ beta
        hessian = (x * (weights * p * (1 - p))[:, None]).T @ x + ridge + 1e-9 * np.eye(len(beta))
        step = np.linalg.solve(hessian, gradient)
        beta = beta - step
        if np.abs(step).max() < 1e-8:
            break
    return beta


def probability(x: np.ndarray, beta: np.ndarray) -> np.ndarray:
    return 1 / (1 + np.exp(-np.clip(x @ beta, -30, 30)))


def design(
    rows: dict[str, np.ndarray],
    names: list[str],
    mask: np.ndarray,
    scale: dict[str, tuple[float, float]],
) -> np.ndarray:
    columns = [np.ones(int(mask.sum()))]
    columns += [(rows[n][mask] - scale[n][0]) / scale[n][1] for n in names]
    return np.column_stack(columns)


def choose_penalty(x: np.ndarray, y: np.ndarray, weights: np.ndarray) -> float:
    fold = np.random.default_rng(SEED).integers(0, FOLDS, len(y))
    losses = []
    for penalty in PENALTIES:
        loss = 0.0
        for k in range(FOLDS):
            train, held = fold != k, fold == k
            p = np.clip(
                probability(x[held], logistic(x[train], y[train], weights[train], penalty)),
                1e-9,
                1 - 1e-9,
            )
            loss -= float((weights[held] * (y[held] * np.log(p) + (1 - y[held]) * np.log(1 - p))).sum())
        losses.append(loss)
    return PENALTIES[int(np.argmin(losses))]


def isotonic(values: np.ndarray, labels: np.ndarray, weights: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    order = np.argsort(values, kind="stable")
    blocks: list[list[float]] = []
    for i in order:
        blocks.append(
            [
                float(weights[i] * labels[i]),
                float(weights[i]),
                float(values[i]),
                float(values[i]),
            ]
        )
        while len(blocks) > 1 and (
            blocks[-2][0] * blocks[-1][1] >= blocks[-1][0] * blocks[-2][1] or blocks[-2][3] >= blocks[-1][2]
        ):
            right = blocks.pop()
            blocks[-1] = [
                blocks[-1][0] + right[0],
                blocks[-1][1] + right[1],
                blocks[-1][2],
                right[3],
            ]
    knots = np.array([(b[2] + b[3]) / 2 for b in blocks])
    return knots, np.array([b[0] / b[1] for b in blocks])


def gate(rows: dict[str, np.ndarray], mask: np.ndarray) -> list[str]:
    labels, groups = rows["label"][mask], rows["subset"][mask]
    weights = balanced_weights(labels, groups)
    draws = resamples(labels, groups, RESAMPLES, SEED)
    current = rows["score"][mask]
    kept = ["score"]
    for name in SIGNS:
        if name == "score":
            continue
        values = rows[name][mask]
        if np.ptp(values) == 0:
            continue
        if audit_signal(values, labels, weights, draws, current)["added_ci95"][0] > ADMIT_BITS:
            kept.append(name)
    return kept


def fit(rows: dict[str, np.ndarray], mask: np.ndarray, names: list[str] | None = None) -> dict[str, Any]:
    names = list(names if names is not None else gate(rows, mask))
    labels = rows["label"][mask]
    weights = balanced_weights(labels, rows["subset"][mask])
    admitted = list(names)
    while True:
        scale = {n: (float(rows[n][mask].mean()), float(rows[n][mask].std()) or 1.0) for n in names}
        x = design(rows, names, mask, scale)
        penalty = choose_penalty(x, labels, weights)
        beta = logistic(x, labels, weights, penalty)
        wrong = [n for n, b in zip(names, beta[1:], strict=True) if b * SIGNS[n] < 0]
        if not wrong:
            break
        names = [n for n in names if n not in wrong]
    raw = probability(x, beta)
    knots, levels = isotonic(raw, labels, weights)
    calibrated = np.interp(raw, knots, levels)
    cuts = np.unique(np.quantile(raw, np.linspace(0, 1, 401)))
    groups = rows["subset"][mask]
    gains = [bacc(labels, (raw >= c).astype(float), groups) for c in cuts]
    return {
        "admitted": admitted,
        "inputs": names,
        "penalty": penalty,
        "beta": [float(b) for b in beta],
        "scale": scale,
        "cut": float(cuts[int(np.argmax(gains))]),
        "knots": [float(v) for v in knots],
        "levels": [float(v) for v in levels],
        "training_calibrated_mean": float(calibrated.mean()),
    }


def apply(model: dict[str, Any], rows: dict[str, np.ndarray], mask: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    raw = probability(design(rows, model["inputs"], mask, model["scale"]), np.array(model["beta"]))
    return raw, np.interp(raw, model["knots"], model["levels"])


def two_cuts(raw: np.ndarray, labels: np.ndarray, preds: np.ndarray, groups: np.ndarray) -> tuple[float, float]:
    cells = [
        (np.flatnonzero((groups == g) & (labels == 1)), np.flatnonzero((groups == g) & (labels == 0)))
        for g in np.unique(groups)
    ]

    def by_group(decided: np.ndarray) -> np.ndarray:
        return np.array([(decided[p].mean() + 1 - decided[n].mean()) / 2 for p, n in cells])

    base = by_group(preds.astype(float))
    cuts = np.unique(np.concatenate([[0.0], np.quantile(raw, np.linspace(0, 1, 41)), [1.01]]))
    best = (0.0, 1.01, float(base.mean()))
    for i, low in enumerate(cuts):
        for high in cuts[i:]:
            values = by_group(((raw >= high) | ((preds == 1) & (raw >= low))).astype(float))
            if (values - base).min() >= -0.01 and values.mean() > best[2]:
                best = (float(low), float(high), float(values.mean()))
    return best[0], best[1]


def calibration_error(labels: np.ndarray, p: np.ndarray, weights: np.ndarray) -> float:
    ids = np.minimum((p * 10).astype(int), 9)
    total = 0.0
    for i in range(10):
        here = ids == i
        if here.any():
            w = weights[here]
            total += w.sum() / weights.sum() * abs(float((w * (p[here] - labels[here])).sum() / w.sum()))
    return float(total)


def fano(values: np.ndarray, labels: np.ndarray, weights: np.ndarray) -> dict[str, float]:
    ids = bins(values, 10)
    joint = table((int(ids.max()) + 1, 2), (ids, labels), weights)
    totals = joint.sum(axis=1)
    conditional = float(
        sum(t / totals.sum() * binary_entropy(float(row[1] / t)) for row, t in zip(joint, totals, strict=True) if t > 0)
    )
    return {"conditional_bits": conditional, "error_floor": fano_error(conditional)}


def evaluate(rows: dict[str, np.ndarray], override: bool = False) -> dict[str, Any]:
    labels, subsets = rows["label"], rows["subset"]
    raw, calibrated = np.zeros(len(labels)), np.zeros(len(labels))
    decided = np.zeros(len(labels))
    folds = {}
    for subset in np.unique(subsets):
        held = subsets == subset
        model = fit(rows, ~held)
        raw[held], calibrated[held] = apply(model, rows, held)
        decided[held] = (raw[held] >= model["cut"]).astype(float)
        if override:
            training, _ = apply(model, rows, ~held)
            low, high = two_cuts(training, labels[~held], rows["pred"][~held], subsets[~held])
            model["t_low"], model["t_high"] = low, high
            decided[held] = ((raw[held] >= high) | ((rows["pred"][held] == 1) & (raw[held] >= low))).astype(float)
        folds[str(subset)] = model
    by_subset = {}
    for subset in np.unique(subsets):
        here = subsets == subset
        ones = np.ones(int(here.sum()))
        by_subset[str(subset)] = {
            "claims": int(here.sum()),
            "auroc_score": auroc(labels[here], rows["score"][here], ones),
            "auroc_combined": auroc(labels[here], raw[here], ones),
            "bacc_product": bacc(labels[here], rows["pred"][here].astype(float), subsets[here]),
            "bacc_combined": bacc(labels[here], decided[here], subsets[here]),
        }
    means = {
        k: float(np.mean([e[k] for e in by_subset.values()]))
        for k in ("auroc_score", "auroc_combined", "bacc_product", "bacc_combined")
    }
    weights = balanced_weights(labels, subsets)
    gain = means["auroc_combined"] - means["auroc_score"]
    worst = min(e["bacc_combined"] - e["bacc_product"] for e in by_subset.values())
    return {
        "claims": len(labels),
        **means,
        "auroc_gain": gain,
        "bacc_gain": means["bacc_combined"] - means["bacc_product"],
        "worst_subset_bacc_change": worst,
        "calibration_error": calibration_error(labels, calibrated, weights),
        "calibration_error_score": calibration_error(labels, rows["score"], weights),
        "fano_score": fano(rows["score"], labels, weights),
        "fano_combined": fano(raw, labels, weights),
        "keep": bool(gain >= AUROC_GAIN and worst >= -SUBSET_LOSS),
        "subsets": by_subset,
        "folds": folds,
    }


def markdown(result: dict[str, Any], model: dict[str, Any]) -> str:
    verdict = "Keep the combiner." if result["keep"] else "Stop: the combiner is not ported."
    lines = [
        "# Grounding stage 5: information-gated combiner on LLM-AggreFact dev",
        "",
        (
            f"System `{result['system']}`, run {', '.join(result['runs'])}, {result['claims']} claims, leave one subset out. "
            "The test split was not read. Rule: `docs/prereg/2026-12-08-grounding-s5-combiner.md`."
        ),
        "",
        "## Verdict",
        "",
        verdict,
        "",
        (
            f"- AUROC, mean of held-out subsets: score {result['auroc_score']:.4f}, combined {result['auroc_combined']:.4f}; "
            f"gain {result['auroc_gain']:+.4f}; needed +{AUROC_GAIN}."
        ),
        (
            f"- BAcc: product verdict {100 * result['bacc_product']:.2f}, combined {100 * result['bacc_combined']:.2f}; "
            f"gain {100 * result['bacc_gain']:+.2f}; worst subset {100 * result['worst_subset_bacc_change']:+.2f} (allowed -2)."
        ),
        f"- Expected calibration error: score {result['calibration_error_score']:.3f}, combined {result['calibration_error']:.3f}.",
        (
            f"- H(Y|S): score {result['fano_score']['conditional_bits']:.3f} bits, combined {result['fano_combined']['conditional_bits']:.3f} bits "
            f"(Fano error floor {100 * result['fano_score']['error_floor']:.1f}% and {100 * result['fano_combined']['error_floor']:.1f}%)."
        ),
        "",
        "## By held-out subset",
        "",
        "| subset | claims | AUROC score | AUROC combined | BAcc product | BAcc combined | inputs |",
        "| --- | ---: | ---: | ---: | ---: | ---: | --- |",
    ]
    for name, e in result["subsets"].items():
        lines.append(
            f"| {name} | {e['claims']} | {e['auroc_score']:.3f} | {e['auroc_combined']:.3f} | {100 * e['bacc_product']:.1f} "
            f"| {100 * e['bacc_combined']:.1f} | {', '.join(result['folds'][name]['inputs'])} |"
        )
    coefficients = ", ".join(
        f"{n} {b:+.3f}" for n, b in zip(["intercept", *model["inputs"]], model["beta"], strict=True)
    )
    lines += [
        "",
        "## Model fitted on all of dev (standardised coefficients)",
        "",
        f"Gate admitted: {', '.join(model['admitted'])}.",
        "",
        coefficients + ".",
    ]
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description="Apply the stage 5 rule to AggreFact dev probe shards")
    parser.add_argument("--shards", nargs="+", required=True)
    parser.add_argument("--system", required=True)
    parser.add_argument("--override", action="store_true", help="the redesigned variant")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    directories = [Path(d) for d in args.shards]
    heads = [json.loads(p.read_text(encoding="utf-8")) for d in directories for p in sorted(d.glob("*.json"))]
    if {h["split"] for h in heads} != {"dev"}:
        raise SystemExit("the rule is measured on dev only")
    rows = rows_of(read(directories), args.system)
    result = {
        "system": args.system,
        "runs": sorted({h["run"]["id"] for h in heads}),
        **evaluate(rows, args.override),
    }
    model = fit(rows, np.ones(len(rows["label"]), dtype=bool))
    result["model"] = model
    out = Path(args.out)
    text = markdown(result, model)
    out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    out.with_suffix(".md").write_text(text, encoding="utf-8", newline="\n")
    print(text)


if __name__ == "__main__":
    main()

import argparse
import json
import sys
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python"))

from ablation import read

from lumen_lab.stats import clopper_pearson_upper

SEED = 0
FIT_SHARE = 0.6
DELTA = 0.05
TARGET = 0.95
GRID = 101
RESAMPLES = 1000


def rows_of(subsets: dict[str, dict[int, dict[str, Any]]], system: str) -> dict[str, np.ndarray]:
    out: dict[str, list[Any]] = {k: [] for k in ("subset", "label", "pred", "score", "number", "name", "mass")}
    for subset, by_index in sorted(subsets.items()):
        for _, record in sorted(by_index.items()):
            entry = record["systems"].get(system)
            if not entry or entry.get("error") or entry.get("score") is None:
                continue
            out["subset"].append(subset)
            out["label"].append(int(record["label"]))
            out["pred"].append(int(entry["pred"]))
            out["score"].append(float(entry["score"]))
            out["number"].append(bool(entry["signals"]["novel_number"]))
            out["name"].append(bool(entry["signals"]["novel_name"]))
            out["mass"].append(float(entry["signals"]["novel_mass"]))
    return {k: np.array(v) for k, v in out.items()}


def split(subsets: np.ndarray, seed: int = SEED, share: float = FIT_SHARE) -> np.ndarray:
    rng = np.random.default_rng(seed)
    fit = np.zeros(len(subsets), dtype=bool)
    for name in np.unique(subsets):
        members = np.flatnonzero(subsets == name)
        fit[rng.permutation(members)[: round(share * len(members))]] = True
    return fit


def decided(labels: np.ndarray, chosen: np.ndarray) -> dict[str, Any]:
    n, k = int(chosen.sum()), int((labels[chosen] == 0).sum())
    return {
        "claims": len(labels),
        "decided": n,
        "correct": k,
        "coverage": n / len(labels) if len(labels) else 0.0,
        "accuracy": k / n if n else None,
        "accuracy_lower": 1.0 - clopper_pearson_upper(n - k, n, DELTA),
    }


def bacc(labels: np.ndarray, preds: np.ndarray, subsets: np.ndarray) -> float:
    values = []
    for name in np.unique(subsets):
        here = subsets == name
        positive, negative = here & (labels == 1), here & (labels == 0)
        if positive.any() and negative.any():
            values.append((preds[positive].mean() + 1 - preds[negative].mean()) / 2)
    return float(np.mean(values))


def fit_rule(rows: dict[str, np.ndarray], fit: np.ndarray, use_mass: bool) -> tuple[float, float]:
    labels, subsets, score, mass = (rows[k][fit] for k in ("label", "subset", "score", "mass"))
    steps = np.linspace(0, 1, GRID)
    thresholds = np.unique(np.append(np.quantile(score, steps), 0.5))
    limits = np.unique(np.append(np.quantile(mass, steps), 1.0)) if use_mass else np.array([1.0])
    weights = np.zeros(len(labels))
    names = np.unique(subsets)
    for name in names:
        for label in (0, 1):
            cell = (subsets == name) & (labels == label)
            if cell.any():
                weights[cell] = 1 / (2 * len(names) * cell.sum())
    right = np.where(labels == 1, weights, -weights)
    base = weights[labels == 0].sum()
    value = (score[:, None] >= thresholds[None, :]).T.astype(float) @ (right[:, None] * (mass[:, None] <= limits))
    t, m = np.unravel_index(np.argmax(value + base), value.shape)
    return float(thresholds[t]), float(limits[m])


def apply(rows: dict[str, np.ndarray], rule: tuple[float, float]) -> np.ndarray:
    return ((rows["score"] >= rule[0]) & (rows["mass"] <= rule[1])).astype(float)


def difference(
    labels: np.ndarray, first: np.ndarray, second: np.ndarray, subsets: np.ndarray, rounds: int = RESAMPLES
) -> list[float]:
    rng = np.random.default_rng(SEED)
    strata = [np.flatnonzero((subsets == s) & (labels == y)) for s in np.unique(subsets) for y in (0, 1)]
    strata = [s for s in strata if len(s)]
    draws = []
    for _ in range(rounds):
        d = np.concatenate([s[rng.integers(0, len(s), len(s))] for s in strata])
        draws.append(bacc(labels[d], first[d], subsets[d]) - bacc(labels[d], second[d], subsets[d]))
    return [float(v) for v in np.quantile(draws, [0.025, 0.975])]


def evaluate(rows: dict[str, np.ndarray], rounds: int = RESAMPLES) -> dict[str, Any]:
    fit = split(rows["subset"])
    parts = {"dev-A": fit, "dev-B": ~fit, "dev": np.ones(len(fit), dtype=bool)}
    flags = {
        "novel_number or novel_name": rows["number"] | rows["name"],
        "novel_number": rows["number"],
        "novel_name": rows["name"],
    }
    unsupported = {
        name: {part: decided(rows["label"][here], flag[here]) for part, here in parts.items()}
        for name, flag in flags.items()
    }
    rule_flag = flags["novel_number or novel_name"]
    by_subset = {
        str(s): decided(rows["label"][rows["subset"] == s], rule_flag[rows["subset"] == s])
        for s in np.unique(rows["subset"])
    }
    rules = {"score and mass": fit_rule(rows, fit, True), "score only": fit_rule(rows, fit, False)}
    preds = {"M57 verdicts": rows["pred"].astype(float), **{k: apply(rows, v) for k, v in rules.items()}}
    scored = {}
    for name, pred in preds.items():
        scored[name] = {}
        for part, here in parts.items():
            labels = rows["label"][here]
            scored[name][part] = {
                "bacc": bacc(labels, pred[here], rows["subset"][here]),
                "supported_kept": float(pred[here][labels == 1].mean()),
                "unsupported_caught": float(1 - pred[here][labels == 0].mean()),
            }
    held = ~fit
    gains = {
        f"score and mass minus {other}": difference(
            rows["label"][held], preds["score and mass"][held], preds[other][held], rows["subset"][held], rounds
        )
        for other in ("M57 verdicts", "score only")
    }
    return {
        "seed": SEED,
        "fit_share": FIT_SHARE,
        "delta": DELTA,
        "claims": len(fit),
        "unsupported_side": unsupported,
        "unsupported_side_by_subset": by_subset,
        "ship_unsupported_side": unsupported["novel_number or novel_name"]["dev-B"]["accuracy_lower"] >= TARGET,
        "rules": {name: {"t_low": t, "m": m} for name, (t, m) in rules.items()},
        "bacc": scored,
        "gain_ci95_dev_b": gains,
    }


def pct(value: float | None) -> str:
    return "" if value is None else f"{100 * value:.1f}"


def markdown(result: dict[str, Any], audit: dict[str, Any]) -> str:
    lines = [
        "# Grounding stage 1: evidence of absence on LLM-AggreFact dev",
        "",
        f"System `{result['system']}`, run {', '.join(result['runs'])}, harness commit {', '.join(result['harness'])}. "
        f"{result['claims']} claims. dev-A is {100 * result['fit_share']:.0f}% of each subset (seed {result['seed']}), "
        "dev-B the rest. The test split was not read.",
        "",
        "## Verdict",
        "",
        result["verdict"],
        "",
        "## Admission (information added to the score, pooled)",
        "",
        "| signal | AUROC | I(Y;S) bits | added bits | 95% CI | admitted |",
        "| --- | ---: | ---: | ---: | --- | --- |",
    ]
    names = ("novel_number", "novel_name", "novel_mass")
    for name in names:
        entry = audit["pooled"]["signals"][name]
        low, high = entry["added_ci95"]
        lines.append(
            f"| {name} | {entry['auroc']:.3f} | {entry['information_bits']:.4f} | {entry['added_bits']:.4f} "
            f"| {low:.4f} to {high:.4f} | {'yes' if entry['admitted'] else 'no'} |"
        )
    per_subset = [
        f"{name} {sum(bool(part['signals'][name].get('admitted')) for part in audit['subsets'].values())}"
        for name in names
    ]
    lines += [
        "",
        f"Subsets of {len(audit['subsets'])} that pass the same gate alone: {', '.join(per_subset)}.",
        "",
        "AUROC ranks support, so a novelty signal that marks unsupported claims is below 0.5.",
        "",
        "## Likelihood ratios, pooled",
        "",
        "| signal | from | to | claims | LR(unsupported) |",
        "| --- | ---: | ---: | ---: | ---: |",
    ]
    for name in names:
        for row in audit["pooled"]["signals"][name]["lr_curve"]:
            lines.append(
                f"| {name} | {row['from']:.3f} | {row['to']:.3f} | {row['claims']} | {row['lr_unsupported']:.2f} |"
            )
    lines += [
        "",
        "## Unsupported side",
        "",
        "Decide unsupported when the flag is set. The lower bound is one-sided Clopper-Pearson, delta 0.05.",
        "",
        "| flag | part | claims | decided | coverage % | accuracy % | lower bound % |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for name, parts in result["unsupported_side"].items():
        for part, e in parts.items():
            lines.append(
                f"| {name} | {part} | {e['claims']} | {e['decided']} | {pct(e['coverage'])} | {pct(e['accuracy'])} "
                f"| {pct(e['accuracy_lower'])} |"
            )
    lines += [
        "",
        "`novel_number or novel_name` by subset, all of dev:",
        "",
        "| subset | claims | decided | coverage % | accuracy % | lower bound % |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for name, e in result["unsupported_side_by_subset"].items():
        lines.append(
            f"| {name} | {e['claims']} | {e['decided']} | {pct(e['coverage'])} | {pct(e['accuracy'])} "
            f"| {pct(e['accuracy_lower'])} |"
        )
    lines += [
        "",
        "## Supported if score >= t_low and novel_mass <= m",
        "",
        "Cut-offs are fitted on dev-A for the highest mean balanced accuracy over subsets. "
        "`score only` fits t_low alone, to separate what the mass adds.",
        "",
    ]
    lines += [f"- {name}: t_low = {r['t_low']:.4f}, m = {r['m']:.4f}" for name, r in result["rules"].items()]
    lines += [
        "",
        "| rule | part | BAcc | supported kept % | unsupported caught % |",
        "| --- | --- | ---: | ---: | ---: |",
    ]
    for name, parts in result["bacc"].items():
        for part, e in parts.items():
            lines.append(
                f"| {name} | {part} | {pct(e['bacc'])} | {pct(e['supported_kept'])} | {pct(e['unsupported_caught'])} |"
            )
    lines.append("")
    for name, (low, high) in result["gain_ci95_dev_b"].items():
        lines.append(f"- dev-B, {name}: 95% bootstrap interval {100 * low:+.1f} to {100 * high:+.1f} points")
    return "\n".join(lines) + "\n"


def verdict(result: dict[str, Any], audit: dict[str, Any]) -> str:
    signals = audit["pooled"]["signals"]
    passed = [n for n in ("novel_number", "novel_name", "novel_mass") if signals[n]["admitted"]]
    go = (
        f"Go: {', '.join(passed)} passed the admission rule and go to the stage 5 combiner."
        if passed
        else "Stop: no signal passed the admission rule."
    )
    side = result["unsupported_side"]["novel_number or novel_name"]["dev-B"]
    ship = "ships" if result["ship_unsupported_side"] else "does not ship"
    return (
        f"{go} The unsupported-side rule {ship}: on dev-B it decides {pct(side['coverage'])}% of claims at "
        f"{pct(side['accuracy'])}% accuracy, lower bound {pct(side['accuracy_lower'])}% against a 95% requirement."
    )


def main() -> None:
    parser = argparse.ArgumentParser(description="Apply the stage 1 rules to AggreFact dev probe shards")
    parser.add_argument("--shards", nargs="+", required=True)
    parser.add_argument("--system", required=True)
    parser.add_argument("--audit", required=True, help="infoaudit JSON of the same shards")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    directories = [Path(d) for d in args.shards]
    heads = [json.loads(p.read_text(encoding="utf-8")) for d in directories for p in sorted(d.glob("*.json"))]
    if {h["split"] for h in heads} != {"dev"}:
        raise SystemExit("rules are fitted and measured on dev only")
    audit = json.loads(Path(args.audit).read_text(encoding="utf-8"))
    result = {
        "system": args.system,
        "runs": sorted({h["run"]["id"] for h in heads}),
        "harness": sorted({h["run"]["commit"] for h in heads}),
        **evaluate(rows_of(read(directories), args.system)),
    }
    result["verdict"] = verdict(result, audit)
    out = Path(args.out)
    out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    out.with_suffix(".md").write_text(markdown(result, audit), encoding="utf-8", newline="\n")
    print(markdown(result, audit))


if __name__ == "__main__":
    main()

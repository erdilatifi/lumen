import argparse
import json
import sys
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

import certified
import combine
from ablation import read
from absence_eval import bacc, split
from infoaudit import auroc

RESAMPLES = 2000
SEED = 0
GAIN_AUROC = 0.03
GAIN_BACC = 0.02
PRECISION = 0.95


def paired(subsets: dict[str, dict[int, dict[str, Any]]], systems: list[str]) -> dict[str, dict[int, dict[str, Any]]]:
    def scored(record: dict[str, Any]) -> bool:
        entries = [record["systems"].get(s) for s in systems]
        return all(e and not e.get("error") and e.get("score") is not None for e in entries)

    return {name: {i: r for i, r in by_index.items() if scored(r)} for name, by_index in subsets.items()}


def held_out_decisions(labels: np.ndarray, scores: np.ndarray, subsets: np.ndarray) -> np.ndarray:
    decided = np.zeros(len(labels))
    for name in np.unique(subsets):
        held = subsets == name
        cuts = np.unique(np.quantile(scores[~held], np.linspace(0, 1, 401)))
        values = [bacc(labels[~held], (scores[~held] >= c).astype(float), subsets[~held]) for c in cuts]
        decided[held] = (scores[held] >= cuts[int(np.argmax(values))]).astype(float)
    return decided


def mean_auroc(labels: np.ndarray, scores: np.ndarray, subsets: np.ndarray, counts: np.ndarray) -> float:
    return float(
        np.mean([auroc(labels[subsets == s], scores[subsets == s], counts[subsets == s]) for s in np.unique(subsets)])
    )


def mean_bacc(labels: np.ndarray, decided: np.ndarray, subsets: np.ndarray, counts: np.ndarray) -> float:
    values = []
    for name in np.unique(subsets):
        here = subsets == name
        yes, no = counts[here] * (labels[here] == 1), counts[here] * (labels[here] == 0)
        values.append(((yes * decided[here]).sum() / yes.sum() + (no * (1 - decided[here])).sum() / no.sum()) / 2)
    return float(np.mean(values))


def intervals(base: dict[str, np.ndarray], other: dict[str, np.ndarray]) -> dict[str, list[float]]:
    labels, subsets = base["label"], base["subset"]
    decided = [held_out_decisions(labels, r["score"], subsets) for r in (base, other)]
    rng = np.random.default_rng(SEED)
    members = [np.flatnonzero(subsets == s) for s in np.unique(subsets)]
    gains: dict[str, list[float]] = {"auroc": [], "bacc": []}
    for _ in range(RESAMPLES):
        counts = np.zeros(len(labels))
        for ids in members:
            np.add.at(counts, rng.choice(ids, len(ids)), 1)
        gains["auroc"].append(
            mean_auroc(labels, other["score"], subsets, counts) - mean_auroc(labels, base["score"], subsets, counts)
        )
        gains["bacc"].append(
            mean_bacc(labels, decided[1], subsets, counts) - mean_bacc(labels, decided[0], subsets, counts)
        )
    return {k: [float(v) for v in np.percentile(g, [2.5, 97.5])] for k, g in gains.items()}


def measure(rows: dict[str, np.ndarray], certified_rows: dict[str, np.ndarray]) -> dict[str, Any]:
    labels, subsets = rows["label"], rows["subset"]
    ones = np.ones(len(labels))
    combined = combine.evaluate(rows, True)
    model = certified.fit(certified_rows, True, True)
    second = ~split(certified_rows["subset"])
    total = certified.report(certified_rows, second, model)["pooled"]["total"]
    return {
        "auroc": mean_auroc(labels, rows["score"], subsets, ones),
        "bacc_held_out_cut": mean_bacc(labels, held_out_decisions(labels, rows["score"], subsets), subsets, ones),
        "auroc_combined": combined["auroc_combined"],
        "bacc_combined": combined["bacc_combined"],
        "bacc_product": mean_bacc(labels, rows["pred"].astype(float), subsets, ones),
        "coverage": total["coverage"],
        "precision": total["accuracy"],
        "precision_ci95": total["ci95"],
        "subsets": {
            str(s): {
                "claims": int((subsets == s).sum()),
                "auroc": auroc(labels[subsets == s], rows["score"][subsets == s], ones[subsets == s]),
                "bacc_product": bacc(
                    labels[subsets == s], rows["pred"][subsets == s].astype(float), subsets[subsets == s]
                ),
            }
            for s in np.unique(subsets)
        },
    }


def lines_of_rule(base: dict[str, Any], other: dict[str, Any], ci: dict[str, list[float]]) -> dict[str, bool]:
    return {
        "1 score alone": other["auroc"] - base["auroc"] >= GAIN_AUROC
        and other["bacc_held_out_cut"] - base["bacc_held_out_cut"] >= GAIN_BACC
        and ci["auroc"][0] > 0
        and ci["bacc"][0] > 0,
        "2 with the combiner": other["auroc_combined"] - base["auroc_combined"] >= GAIN_AUROC
        and other["bacc_combined"] - base["bacc_combined"] >= GAIN_BACC,
        "3 product verdict": other["bacc_product"] >= base["bacc_product"],
        "4 decided claims": other["coverage"] >= base["coverage"] and (other["precision"] or 0) >= PRECISION,
    }


def markdown(result: dict[str, Any]) -> str:
    base = result["systems"][result["base"]]
    lines = [
        "# Grounding stage 8: fine-tuned verifiers on LLM-AggreFact dev",
        "",
        (
            f"Run {', '.join(result['runs'])}, {result['claims']} claims scored by every system, "
            f"base `{result['base']}`. "
            "The test split was not read. Rule: `docs/prereg/2026-12-08-grounding-s8-finetune.md`."
        ),
        "",
        "| system | AUROC | BAcc, held-out cut | AUROC combined | BAcc combined | BAcc product | decided (dev-B) |",
        "| --- | ---: | ---: | ---: | ---: | ---: | --- |",
    ]
    for name, e in result["systems"].items():
        precision = "n/a" if e["precision"] is None else f"{100 * e['precision']:.1f}"
        lines.append(
            f"| `{name.partition('+')[2] or 'shipped'}` | {e['auroc']:.4f} | {100 * e['bacc_held_out_cut']:.2f} "
            f"| {e['auroc_combined']:.4f} | {100 * e['bacc_combined']:.2f} | {100 * e['bacc_product']:.2f} "
            f"| {100 * e['coverage']:.1f}% at {precision} |"
        )
    for name, e in result["systems"].items():
        if name == result["base"]:
            continue
        ci = e["ci95"]
        lines += [
            "",
            f"## `{name.partition('+')[2]}` against the base",
            "",
            (
                f"- Score alone: AUROC {e['auroc'] - base['auroc']:+.4f} "
                f"[{ci['auroc'][0]:+.4f}, {ci['auroc'][1]:+.4f}], "
                f"BAcc {100 * (e['bacc_held_out_cut'] - base['bacc_held_out_cut']):+.2f} "
                f"[{100 * ci['bacc'][0]:+.2f}, {100 * ci['bacc'][1]:+.2f}]."
            ),
            *[f"- Rule line {k}: {'pass' if v else 'FAIL'}." for k, v in e["rule"].items()],
        ]
    names = list(result["systems"])
    lines += [
        "",
        "## By subset: AUROC",
        "",
        "| subset | " + " | ".join(n.partition("+")[2] or "shipped" for n in names),
    ]
    lines[-1] += " |"
    lines.append("| --- |" + " ---: |" * len(names))
    for subset in base["subsets"]:
        values = " | ".join(f"{result['systems'][n]['subsets'][subset]['auroc']:.3f}" for n in names)
        lines.append(f"| {subset} | {values} |")
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description="Apply the stage 8 rule to AggreFact dev probe shards")
    parser.add_argument("--shards", nargs="+", required=True)
    parser.add_argument("--base", required=True)
    parser.add_argument("--candidates", nargs="+", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    directories = [Path(d) for d in args.shards]
    heads = [json.loads(p.read_text(encoding="utf-8")) for d in directories for p in sorted(d.glob("*.json"))]
    if {h["split"] for h in heads} != {"dev"}:
        raise SystemExit("the rule is measured on dev only")
    systems = [args.base, *args.candidates]
    subsets = paired(read(directories), systems)
    rows = {s: combine.rows_of(subsets, s) for s in systems}
    measured = {s: measure(rows[s], certified.rows_of(subsets, s)) for s in systems}
    for name in args.candidates:
        measured[name]["ci95"] = intervals(rows[args.base], rows[name])
        measured[name]["rule"] = lines_of_rule(measured[args.base], measured[name], measured[name]["ci95"])
    result = {
        "base": args.base,
        "runs": sorted({h["run"]["id"] for h in heads}),
        "claims": len(rows[args.base]["label"]),
        "systems": measured,
    }
    out = Path(args.out)
    text = markdown(result)
    out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    out.with_suffix(".md").write_text(text, encoding="utf-8", newline="\n")
    print(text)


if __name__ == "__main__":
    main()

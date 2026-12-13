import argparse
import json
import math
import sys
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

from ablation import read
from absence_eval import bacc, split
from combine import apply, inputs, two_cuts
from combine import fit as fit_combiner

ALPHA = 0.05
DELTA = 0.05
FIRST = 100
STEP = 25
MIN_CELL = 300
SUPPORTED = ("score", "cover_score", "atom_score", "mean_sentence")
UNSUPPORTED = ("not_score", "not_atom_score", "not_mean_sentence", "novel_mass")
DIMENSIONS = ("named", "multi", "long")
MERGE_ORDER = ("long", "multi", "named")


def log_cdf(k: int, n: int, p: float) -> float:
    terms = [
        math.lgamma(n + 1) - math.lgamma(i + 1) - math.lgamma(n - i + 1) + i * math.log(p) + (n - i) * math.log1p(-p)
        for i in range(k + 1)
    ]
    top = max(terms)
    return top + math.log(sum(math.exp(t - top) for t in terms))


def cp_upper(k: int, n: int, delta: float = DELTA) -> float:
    if n == 0 or k >= n:
        return 1.0
    low, high = k / n, 1.0
    for _ in range(60):
        middle = (low + high) / 2
        if middle > 0 and middle < 1 and log_cdf(k, n, middle) > math.log(delta):
            low = middle
        else:
            high = middle
    return high


def cp_lower(k: int, n: int, delta: float = DELTA) -> float:
    return 0.0 if n == 0 else 1.0 - cp_upper(n - k, n, delta)


def rows_of(subsets: dict[str, dict[int, dict[str, Any]]], system: str) -> dict[str, np.ndarray]:
    out: dict[str, list[Any]] = {}
    for subset, by_index in sorted(subsets.items()):
        for _, record in sorted(by_index.items()):
            entry = record["systems"].get(system)
            if not entry or entry.get("error") or entry.get("score") is None:
                continue
            values = inputs(entry)
            row = {
                "subset": subset,
                "label": int(record["label"]),
                "pred": int(entry["pred"]),
                "named": int(bool(record["claim_named"])),
                "multi": int(len(entry.get("sentences") or []) > 1),
                "long": int(record["claim_words"] >= 25),
                **values,
                "not_score": 1 - values["score"],
                "not_atom_score": 1 - values["atom_score"],
                "not_mean_sentence": 1 - values["mean_sentence"],
            }
            for key, value in row.items():
                out.setdefault(key, []).append(value)
    return {k: np.array(v) for k, v in out.items()}


def cells(rows: dict[str, np.ndarray], kept: list[str]) -> np.ndarray:
    names = np.full(len(rows["label"]), "", dtype=object)
    for dimension in kept:
        names = names + np.array([f"{dimension}={v} " for v in rows[dimension]], dtype=object)
    return np.array([n.strip() or "all" for n in names])


def sequence(signal: np.ndarray, correct: np.ndarray, delta: float = DELTA) -> dict[str, Any] | None:
    order = np.argsort(-signal, kind="stable")
    ranked, right = signal[order], correct[order]
    errors = np.cumsum(~right)
    best = None
    for target in range(FIRST, len(ranked) + 1, STEP):
        threshold = ranked[target - 1]
        n = int(np.searchsorted(-ranked, -threshold, side="right"))
        k = int(errors[n - 1])
        bound = cp_upper(k, n, delta)
        if bound > ALPHA:
            break
        best = {
            "threshold": float(threshold),
            "decided": n,
            "errors": k,
            "bound": bound,
        }
    return best


def decide(rows: dict[str, np.ndarray], mask: np.ndarray, model: dict[str, Any]) -> np.ndarray:
    names = cells(rows, model["strata"])
    sides = np.zeros((2, len(rows["label"])), dtype=bool)
    for index, side in enumerate(("supported", "unsupported")):
        signal = rows[model["signals"][side]]
        for cell, cut in model["cuts"][side].items():
            if cut is not None:
                sides[index] |= (names == cell) & (signal >= cut["threshold"])
    out = np.full(len(rows["label"]), -1)
    out[sides[0] & ~sides[1]] = 1
    out[sides[1] & ~sides[0]] = 0
    return out[mask]


def fit_cells(
    rows: dict[str, np.ndarray],
    mask: np.ndarray,
    signals: dict[str, str],
    strata: list[str],
    delta: float,
) -> dict[str, Any]:
    names = cells(rows, strata)
    cuts: dict[str, dict[str, Any]] = {"supported": {}, "unsupported": {}}
    for side, label in (("supported", 1), ("unsupported", 0)):
        for cell in sorted(set(names[mask])):
            here = mask & (names == cell)
            cuts[side][cell] = sequence(rows[signals[side]][here], rows["label"][here] == label, delta)
    return {"signals": signals, "strata": strata, "cuts": cuts}


def sizes_ok(rows: dict[str, np.ndarray], mask: np.ndarray, strata: list[str]) -> bool:
    _, counts = np.unique(cells(rows, strata)[mask], return_counts=True)
    return bool(counts.min() >= MIN_CELL)


def choose_signals(rows: dict[str, np.ndarray], mask: np.ndarray) -> tuple[dict[str, str], dict[str, int]]:
    chosen, covered = {}, {}
    for side, label, candidates in (
        ("supported", 1, SUPPORTED),
        ("unsupported", 0, UNSUPPORTED),
    ):
        for name in candidates:
            cut = sequence(rows[name][mask], rows["label"][mask] == label)
            covered[f"{side}:{name}"] = 0 if cut is None else cut["decided"]
        chosen[side] = max(candidates, key=lambda n: covered[f"{side}:{n}"])
    return chosen, covered


def violations(rows: dict[str, np.ndarray], mask: np.ndarray, model: dict[str, Any]) -> list[str]:
    names = cells(rows, model["strata"])[mask]
    labels = rows["label"][mask]
    chosen = decide(rows, mask, model)
    failed = []
    for side, label in (("supported", 1), ("unsupported", 0)):
        for cell, cut in model["cuts"][side].items():
            here = (names == cell) & (chosen == label)
            if cut is not None and here.any() and (labels[here] != label).mean() > cut["bound"]:
                failed.append(f"{side} {cell}")
    return failed


def add_combiner(rows: dict[str, np.ndarray], combiner: dict[str, Any]) -> None:
    raw, p = apply(combiner, rows, np.ones(len(rows["label"]), dtype=bool))
    rows["p"], rows["not_p"] = p, 1 - p
    rows["raw"], rows["not_raw"] = raw, 1 - raw
    low, high = combiner["t_low"], combiner["t_high"]
    rows["combined_pred"] = ((raw >= high) | ((rows["pred"] == 1) & (raw >= low))).astype(int)


def fit(rows: dict[str, np.ndarray], use_combiner: bool = False, pooled: bool = False) -> dict[str, Any]:
    first = split(rows["subset"])
    combiner = None
    if use_combiner:
        combiner = fit_combiner(rows, first)
        raw, _ = apply(combiner, rows, first)
        combiner["t_low"], combiner["t_high"] = two_cuts(
            raw, rows["label"][first], rows["pred"][first], rows["subset"][first]
        )
        add_combiner(rows, combiner)
        name = "raw" if pooled else "p"
        signals, covered = {"supported": name, "unsupported": f"not_{name}"}, {}
    else:
        signals, covered = choose_signals(rows, first)
    strata = [] if pooled else list(DIMENSIONS)
    history = []
    while True:
        while strata and not sizes_ok(rows, first, strata):
            strata.remove(next(d for d in MERGE_ORDER if d in strata))
        model = fit_cells(rows, first, signals, strata, DELTA)
        failed = violations(rows, ~first, model)
        history.append({"strata": list(strata), "violations": failed})
        if not failed or not strata:
            break
        strata.remove(next(d for d in MERGE_ORDER if d in strata))
    cells_total = 2 * len(set(cells(rows, strata)[first]))
    simultaneous = fit_cells(rows, first, signals, strata, DELTA / cells_total)
    return {
        **model,
        "signal_coverage": covered,
        "history": history,
        "simultaneous": simultaneous,
        "combiner": combiner,
    }


def part(labels: np.ndarray, chosen: np.ndarray) -> dict[str, Any]:
    out: dict[str, Any] = {"claims": len(labels)}
    for side, label in (("supported", 1), ("unsupported", 0), ("total", None)):
        here = chosen != -1 if label is None else chosen == label
        n = int(here.sum())
        k = int((labels[here] == chosen[here]).sum())
        out[side] = {
            "decided": n,
            "correct": k,
            "coverage": n / len(labels) if len(labels) else 0.0,
            "accuracy": k / n if n else None,
            "ci95": [cp_lower(k, n, 0.025), 1 - cp_lower(n - k, n, 0.025)] if n else None,
        }
    return out


def report(rows: dict[str, np.ndarray], mask: np.ndarray, model: dict[str, Any]) -> dict[str, Any]:
    labels, subsets = rows["label"][mask], rows["subset"][mask]
    chosen = decide(rows, mask, model)
    names = cells(rows, model["strata"])[mask]
    by_subset = {str(s): part(labels[subsets == s], chosen[subsets == s]) for s in np.unique(subsets)}
    return {
        "pooled": part(labels, chosen),
        "mean_subset_coverage": float(np.mean([e["total"]["coverage"] for e in by_subset.values()])),
        "subsets": by_subset,
        "strata": {str(c): part(labels[names == c], chosen[names == c]) for c in np.unique(names)},
        "bacc_every_claim": bacc(labels, rows["pred"][mask].astype(float), subsets),
        "bacc_combined": bacc(labels, rows["combined_pred"][mask].astype(float), subsets)
        if "combined_pred" in rows
        else None,
    }


def pct(value: float | None) -> str:
    return "n/a" if value is None else f"{100 * value:.1f}"


def line(name: str, e: dict[str, Any]) -> str:
    cells_ = [name, str(e["claims"])]
    for side in ("supported", "unsupported", "total"):
        s = e[side]
        interval = "" if s["ci95"] is None else f" [{pct(s['ci95'][0])}, {pct(s['ci95'][1])}]"
        cells_.append(f"{pct(s['coverage'])}% at {pct(s['accuracy'])}{interval}")
    return "| " + " | ".join(cells_) + " |"


def table(title: str, parts: dict[str, dict[str, Any]]) -> list[str]:
    return [
        "",
        f"## {title}",
        "",
        "| | claims | decided supported | decided unsupported | decided in total |",
        "| --- | ---: | --- | --- | --- |",
        *[line(name, e) for name, e in parts.items()],
    ]


def markdown(result: dict[str, Any]) -> str:
    model = result["model"]
    lines = [
        f"# Grounding stage 6: certified abstention on LLM-AggreFact {result['split']}",
        "",
        (
            f"System `{result['system']}`, run {', '.join(result['runs'])}. Thresholds fitted on dev-A only; "
            "rule: `docs/prereg/2026-12-08-grounding-s6-abstention.md`."
        ),
        "",
        "Each cell is: share of claims decided, accuracy on them in %, 95% Clopper-Pearson interval.",
        "",
        f"- Signals: supported `{model['signals']['supported']}`, unsupported `{model['signals']['unsupported']}`.",
        f"- Strata kept: {', '.join(model['strata']) or 'none'}.",
        f"- Average BAcc of the product verdict on every claim: {pct(result['report']['bacc_every_claim'])}.",
        f"- Average BAcc of the stage 5 override verdict on every claim: {pct(result['report']['bacc_combined'])}.",
        f"- Coverage, mean of subsets: {pct(result['report']['mean_subset_coverage'])}%.",
    ]
    lines += table("Pooled", {"all": result["report"]["pooled"]})
    if "simultaneous" in result:
        lines += table("Simultaneous bound", {"all": result["simultaneous"]["pooled"]})
    lines += table("By stratum", result["report"]["strata"])
    lines += table("By subset", result["report"]["subsets"])
    lines += [
        "",
        "## Thresholds",
        "",
        "| side | stratum | threshold | dev-A decided | dev-A errors | bound |",
    ]
    lines += ["| --- | --- | ---: | ---: | ---: | ---: |"]
    for side, by_cell in model["cuts"].items():
        for cell, cut in by_cell.items():
            if cut is None:
                lines.append(f"| {side} | {cell} | never | 0 | 0 | |")
            else:
                lines.append(
                    f"| {side} | {cell} | {cut['threshold']:.4f} | {cut['decided']} | {cut['errors']} "
                    f"| {cut['bound']:.4f} |"
                )
    return "\n".join(lines) + "\n"


def load(directories: list[Path], system: str, expected: str) -> tuple[dict[str, np.ndarray], list[str]]:
    heads = [json.loads(p.read_text(encoding="utf-8")) for d in directories for p in sorted(d.glob("*.json"))]
    if {h["split"] for h in heads} != {expected}:
        raise SystemExit(f"expected {expected} shards")
    return rows_of(read(directories), system), sorted({h["run"]["id"] for h in heads})


def main() -> None:
    parser = argparse.ArgumentParser(description="Fit certified abstention on dev, or apply a frozen fit to test")
    parser.add_argument("--shards", nargs="+", required=True)
    parser.add_argument("--system", required=True)
    parser.add_argument(
        "--frozen",
        help="dev result JSON; its thresholds are applied to the test shards",
    )
    parser.add_argument("--combiner", help="stage 5 JSON, used only if it kept the combiner")
    parser.add_argument("--pooled", action="store_true", help="the variant: raw combiner output, no strata")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    split_name = "test" if args.frozen else "dev"
    rows, runs = load([Path(d) for d in args.shards], args.system, split_name)
    frozen = json.loads(Path(args.frozen).read_text(encoding="utf-8")) if args.frozen else None
    stage5 = json.loads(Path(args.combiner).read_text(encoding="utf-8")) if args.combiner else None
    if frozen:
        model = frozen["model"]
        if model.get("combiner"):
            add_combiner(rows, model["combiner"])
    else:
        model = fit(rows, bool(stage5 and stage5["keep"]), args.pooled)
    mask = np.ones(len(rows["label"]), dtype=bool) if frozen else ~split(rows["subset"])
    result: dict[str, Any] = {
        "split": split_name if frozen else "dev-B",
        "system": args.system,
        "runs": runs,
        "model": model,
        "report": report(rows, mask, model),
        "simultaneous": report(rows, mask, model["simultaneous"]),
    }
    out = Path(args.out)
    text = markdown(result)
    out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    out.with_suffix(".md").write_text(text, encoding="utf-8", newline="\n")
    print(text)


if __name__ == "__main__":
    main()

import argparse
import json
import sys
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

from ablation import read
from absence_eval import split
from certified import FIRST, STEP, cp_lower, cp_upper
from combine import apply, inputs
from combine import fit as fit_combiner

DELTA = 0.05
LEVELS = (0.90, 0.95, 0.98)
MIN_SHARE = 0.01
GUARD_REASONS = {
    "number_mismatch",
    "negation_mismatch",
    "entity_mismatch",
    "unit_mismatch",
    "date_mismatch",
    "version_mismatch",
    "identifier_mismatch",
}
SUPPORTED = ("p", "score", "atom_score", "cover_score", "mean_sentence", "full")
UNSUPPORTED = ("not_p", "not_score", "not_atom_score", "novel_mass", "guards", "not_full")
CURVE_STEP = 25
TOP_SIZES = (100, 300, 1000)


def load(directories: list[Path], system: str, product: tuple[list[Path], str] | None) -> dict[str, np.ndarray]:
    probe = read(directories)
    scored: dict[tuple[str, int], float] = {}
    if product:
        from ship import load as load_product
        from ship import reduce

        sentences = load_product(product[0], product[1])
        rows = reduce(sentences)
        ids = sentences["response"]
        first = np.r_[0, np.flatnonzero(np.diff(ids)) + 1]
        shown = np.where(np.isnan(sentences["probability"]), sentences["score"], sentences["probability"])
        low = np.minimum.reduceat(shown, first)
        scored = {(str(s), int(i)): float(v) for s, i, v in zip(rows["subset"], rows["index"], low, strict=True)}
    out: dict[str, list[Any]] = {}
    for subset, by_index in sorted(probe.items()):
        for index, record in sorted(by_index.items()):
            entry = record["systems"].get(system)
            if not entry or entry.get("error") or entry.get("score") is None:
                continue
            if product and (subset, int(index)) not in scored:
                continue
            values = inputs(entry)
            reasons = {r for s in entry.get("sentences") or [] for r in s.get("reasons", [])}
            row = {
                "subset": subset,
                "index": int(index),
                "label": int(record["label"]),
                "pred": int(entry["pred"]),
                **values,
                "flag_guard": float(bool(reasons & GUARD_REASONS) or values["novel_number"] or signals_name(entry)),
                "p": scored.get((subset, int(index)), values["score"]),
            }
            for key, value in row.items():
                out.setdefault(key, []).append(value)
    rows = {k: np.array(v) for k, v in out.items()}
    rows["not_p"] = 1 - rows["p"]
    rows["not_score"] = 1 - rows["score"]
    rows["not_atom_score"] = 1 - rows["atom_score"]
    return rows


def signals_name(entry: dict[str, Any]) -> bool:
    return bool(entry["signals"].get("novel_name"))


def add_full(rows: dict[str, np.ndarray], fit_mask: np.ndarray) -> dict[str, Any]:
    model = fit_combiner(rows, fit_mask)
    raw, _ = apply(model, rows, np.ones(len(rows["label"]), dtype=bool))
    rows["full"], rows["not_full"] = raw, 1 - raw
    rows["guards"] = rows["flag_guard"] * 2 + rows["not_p"]
    return model


def sequence(signal: np.ndarray, correct: np.ndarray, alpha: float) -> dict[str, Any] | None:
    order = np.argsort(-signal, kind="stable")
    ranked, right = signal[order], correct[order]
    errors = np.cumsum(~right)
    best = None
    for target in range(FIRST, len(ranked) + 1, STEP):
        threshold = ranked[target - 1]
        n = int(np.searchsorted(-ranked, -threshold, side="right"))
        k = int(errors[n - 1])
        bound = cp_upper(k, n, DELTA)
        if bound > alpha:
            break
        best = {"threshold": float(threshold), "decided": n, "errors": k, "bound": bound}
    return best


def interval(k: int, n: int) -> list[float] | None:
    return [cp_lower(k, n, 0.025), 1 - cp_lower(n - k, n, 0.025)] if n else None


def curve(signal: np.ndarray, correct: np.ndarray) -> list[list[float]]:
    order = np.argsort(-signal, kind="stable")
    errors = np.cumsum(~correct[order])
    points = list(range(CURVE_STEP, len(order) + 1, CURVE_STEP))
    return [[n / len(order), float(errors[n - 1] / n)] for n in points]


def frontier(signal: np.ndarray, correct: np.ndarray, level: float) -> float:
    order = np.argsort(-signal, kind="stable")
    precision = np.cumsum(correct[order]) / np.arange(1, len(order) + 1)
    ok = np.flatnonzero(precision >= level)
    return float((ok.max() + 1) / len(order)) if len(ok) else 0.0


def top_precision(signal: np.ndarray, correct: np.ndarray, sizes: tuple[int, ...]) -> dict[str, float]:
    order = np.argsort(-signal, kind="stable")
    return {str(n): float(correct[order[:n]].mean()) for n in sizes if n <= len(order)}


def side_result(
    rows: dict[str, np.ndarray], first: np.ndarray, candidates: tuple[str, ...], label: int, level: float
) -> dict[str, Any]:
    correct = rows["label"] == label
    chosen, cut, widest = candidates[0], None, -1
    for name in candidates:
        found = sequence(rows[name][first], correct[first], 1 - level)
        decided = 0 if found is None else found["decided"]
        if decided > widest:
            chosen, cut, widest = name, found, decided
    held = ~first
    out: dict[str, Any] = {"signal": chosen, "fit": cut, "candidates_dev_a": {}}
    out["top_precision_all_dev"] = {name: top_precision(rows[name], correct, TOP_SIZES) for name in candidates}
    for name in candidates:
        found = sequence(rows[name][first], correct[first], 1 - level)
        out["candidates_dev_a"][name] = 0 if found is None else found["decided"]
    if cut is None:
        out |= {
            "decided_b": 0,
            "correct_b": 0,
            "coverage_b": 0.0,
            "coverage_ci": interval(0, int(held.sum())),
            "precision_b": None,
        }
        out["precision_ci"] = None
        out["certified"] = False
        out["frontier_all_dev"] = frontier(rows[chosen], correct, level)
        return out
    chosen_b = held & (rows[chosen] >= cut["threshold"])
    n, k = int(chosen_b.sum()), int(correct[chosen_b].sum())
    out |= {
        "decided_b": n,
        "correct_b": k,
        "coverage_b": n / int(held.sum()),
        "coverage_ci": interval(n, int(held.sum())),
        "precision_b": k / n if n else None,
        "precision_ci": interval(k, n),
        "precision_lower_b": cp_lower(k, n, DELTA) if n else 0.0,
        "coverage_a": cut["decided"] / int(first.sum()),
        "certified": bool(n and cp_lower(k, n, DELTA) >= level and n / int(held.sum()) >= MIN_SHARE),
        "frontier_all_dev": frontier(rows[chosen], correct, level),
    }
    return out


def overall(rows: dict[str, np.ndarray], first: np.ndarray, sides: dict[str, Any]) -> dict[str, Any]:
    held = ~first
    pick = {}
    for side in ("supported", "unsupported"):
        cut = sides[side]["fit"]
        pick[side] = (
            np.zeros(len(first), dtype=bool) if cut is None else rows[sides[side]["signal"]] >= cut["threshold"]
        )
    chosen = np.full(len(first), -1)
    chosen[pick["supported"] & ~pick["unsupported"]] = 1
    chosen[pick["unsupported"] & ~pick["supported"]] = 0
    here = held & (chosen != -1)
    n, k = int(here.sum()), int((rows["label"][here] == chosen[here]).sum())
    return {
        "decided_b": n,
        "correct_b": k,
        "coverage_b": n / int(held.sum()),
        "coverage_ci": interval(n, int(held.sum())),
        "precision_b": k / n if n else None,
        "precision_ci": interval(k, n),
        "precision_lower_b": cp_lower(k, n, DELTA) if n else 0.0,
    }


def percent(value: float | None) -> str:
    return "n/a" if value is None else f"{100 * value:.1f}"


def ci_text(value: list[float] | None) -> str:
    return "" if value is None else f" [{percent(value[0])}, {percent(value[1])}]"


def markdown(result: dict[str, Any]) -> str:
    lines = [
        "# Risk-coverage report on LLM-AggreFact dev",
        "",
        (
            f"System `{result['system']}`{result['product_note']}, {result['claims']} claims, dev-A {result['dev_a']} and dev-B "
            f"{result['dev_b']}. Thresholds are fitted on dev-A by a fixed sequence under a one-sided Clopper-Pearson "
            "bound (delta 0.05) and applied unchanged to dev-B. The test split was not read. "
            "Rule: `docs/prereg/2026-12-09-two-sided-abstention.md`."
        ),
        "",
        "Coverage is the share of dev-B claims decided; precision is the share of those that are right. Intervals are 95% Clopper-Pearson. "
        "A side is certified if the one-sided lower bound of its dev-B precision is at least the level and it decides at least 1% of dev-B.",
        "",
        "| precision level | side | signal | dev-A coverage % | dev-B coverage % | dev-B precision % | lower bound % | certified | all-dev point frontier % |",
        "| ---: | --- | --- | ---: | --- | --- | ---: | --- | ---: |",
    ]
    for level, entry in result["levels"].items():
        for side in ("supported", "unsupported"):
            s = entry[side]
            lines.append(
                f"| {float(level):.2f} | {side} | {s['signal']} | {percent(s.get('coverage_a', 0.0))} "
                f"| {percent(s['coverage_b'])}{ci_text(s['coverage_ci'])} | {percent(s['precision_b'])}{ci_text(s['precision_ci'])} "
                f"| {percent(s.get('precision_lower_b'))} | {'yes' if s['certified'] else 'no'} | {percent(s['frontier_all_dev'])} |"
            )
        o = entry["overall"]
        lines.append(
            f"| {float(level):.2f} | overall | both | | {percent(o['coverage_b'])}{ci_text(o['coverage_ci'])} "
            f"| {percent(o['precision_b'])}{ci_text(o['precision_ci'])} | {percent(o['precision_lower_b'])} "
            f"| {'yes' if o['certified'] else 'no'} | |"
        )
    lines += ["", "## Verdict", ""]
    lines.append(result["verdict"])
    lines += ["", "## Dev-A claims decided at 95% by each candidate signal", ""]
    for side in ("supported", "unsupported"):
        found = result["levels"]["0.95"][side]["candidates_dev_a"]
        lines.append(f"- {side}: " + ", ".join(f"`{k}` {v}" for k, v in found.items()))
    lines += [
        "",
        "## Point precision of the highest-ranked claims, all of dev (description only)",
        "",
        "| side | signal | top 100 % | top 300 % | top 1000 % |",
        "| --- | --- | ---: | ---: | ---: |",
    ]
    for side in ("supported", "unsupported"):
        for name, sizes in result["levels"]["0.95"][side]["top_precision_all_dev"].items():
            lines.append(f"| {side} | `{name}` | " + " | ".join(percent(sizes.get(str(n))) for n in TOP_SIZES) + " |")
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description="Risk-coverage report, both sides, on dev")
    parser.add_argument("--shards", nargs="+", required=True, help="probe shards with the stage 1 to 4 signals")
    parser.add_argument("--system", required=True)
    parser.add_argument("--product-shards", nargs="+", help="product run carrying the combiner's probability")
    parser.add_argument("--product-system")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    product = ([Path(d) for d in args.product_shards], args.product_system) if args.product_shards else None
    rows = load([Path(d) for d in args.shards], args.system, product)
    first = split(rows["subset"])
    add_full(rows, first)
    levels = {}
    for level in LEVELS:
        entry = {
            "supported": side_result(rows, first, SUPPORTED, 1, level),
            "unsupported": side_result(rows, first, UNSUPPORTED, 0, level),
        }
        entry["overall"] = overall(rows, first, entry)
        entry["overall"]["certified"] = bool(
            entry["overall"]["precision_lower_b"] >= level and entry["overall"]["coverage_b"] >= MIN_SHARE
        )
        levels[f"{level:.2f}"] = entry
    curves = {
        name: curve(rows[name], rows["label"] == (1 if name in SUPPORTED else 0))
        for name in dict.fromkeys(SUPPORTED + UNSUPPORTED)
    }
    at = levels["0.95"]
    kept = at["overall"]["coverage_b"] > at["supported"]["coverage_b"] and at["overall"]["precision_lower_b"] >= 0.95
    verdict = (
        "The two-sided change is kept: at 95% the overall dev-B coverage exceeds the supported side alone and its lower bound holds."
        if kept
        else (
            "The two-sided change is not met: at 95% the unsupported side "
            f"{'is' if at['unsupported']['certified'] else 'is not'} certified and the overall dev-B coverage "
            f"({percent(at['overall']['coverage_b'])}%) "
            f"{'does' if at['overall']['coverage_b'] > at['supported']['coverage_b'] else 'does not'} exceed the supported side alone "
            f"({percent(at['supported']['coverage_b'])}%) with a lower bound of {percent(at['overall']['precision_lower_b'])}%."
        )
    )
    result = {
        "system": args.system,
        "product_note": f" joined with product run `{args.product_system}`"
        if product
        else " (no product run joined; `p` is the product score)",
        "claims": len(rows["label"]),
        "dev_a": int(first.sum()),
        "dev_b": int((~first).sum()),
        "levels": levels,
        "verdict": verdict,
        "kept": bool(kept),
        "curves": curves,
    }
    out = Path(args.out)
    out.with_suffix(".json").write_text(json.dumps(result, indent=1) + "\n", encoding="utf-8", newline="\n")
    text = markdown(result)
    out.with_suffix(".md").write_text(text, encoding="utf-8", newline="\n")
    print(text)


if __name__ == "__main__":
    main()

import argparse
import json
import sys
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

from ablation import read
from absence_eval import bacc
from combine import SIGNS, fit
from infoaudit import auroc

FORMAT = "lumen-combiner/1"
INPUTS = ("score", "novel_number", "novel_mass")
CUT_STEPS = 41
SUBSET_LOSS_TRAIN = 0.0
AUROC_GAIN = 0.01
BACC_GAIN = 0.005
SUBSET_LOSS = 0.02
PARITY_TOLERANCE = 1e-4
RAISE = ("uncertain", "unsupported", "partial")


def load(directories: list[Path], system: str) -> dict[str, np.ndarray]:
    return sentences_of(read(directories), system)


def sentences_of(subsets: dict[str, dict[int, dict[str, Any]]], system: str) -> dict[str, np.ndarray]:
    cols: dict[str, list[Any]] = {k: [] for k in ("subset", "index", "label", "pred", "response", "verdict", "n")}
    cols |= {k: [] for k in ("score", "novel_number", "novel_mass", "probability", "has")}
    response = 0
    for subset, by_index in sorted(subsets.items()):
        for index, record in sorted(by_index.items()):
            entry = record["systems"].get(system)
            if not entry or entry.get("error") or entry.get("score") is None or not entry.get("sentences"):
                continue
            for sentence in entry["sentences"]:
                signals = sentence.get("signals")
                cols["subset"].append(subset)
                cols["index"].append(int(index))
                cols["label"].append(int(record["label"]))
                cols["pred"].append(int(entry["pred"]))
                cols["response"].append(response)
                cols["verdict"].append(sentence["verdict"])
                cols["n"].append(len(entry["sentences"]))
                cols["has"].append(signals is not None)
                cols["score"].append(float(signals["score"]) if signals else float(sentence["score"]))
                cols["novel_number"].append(float(signals["novel_number"]) if signals else 0.0)
                cols["novel_mass"].append(float(signals["novel_mass"]) if signals else 0.0)
                cols["probability"].append(
                    float(sentence["probability"]) if sentence.get("probability") is not None else np.nan
                )
            response += 1
    return {k: np.array(v) for k, v in cols.items()}


def reduce(sentences: dict[str, np.ndarray]) -> dict[str, np.ndarray]:
    ids = sentences["response"]
    first = np.r_[0, np.flatnonzero(np.diff(ids)) + 1]
    rows: dict[str, np.ndarray] = {
        "subset": sentences["subset"][first],
        "label": sentences["label"][first],
        "pred": sentences["pred"][first],
        "index": sentences["index"][first],
    }
    score = np.where(sentences["has"], sentences["score"], 0.0)
    rows["score"] = np.minimum.reduceat(score, first)
    rows["novel_number"] = np.maximum.reduceat(sentences["novel_number"], first)
    rows["novel_mass"] = np.maximum.reduceat(sentences["novel_mass"], first)
    for name in SIGNS:
        rows.setdefault(name, np.zeros(len(first)))
    return rows


def sentence_probability(model: dict[str, Any], sentences: dict[str, np.ndarray]) -> np.ndarray:
    z = np.full(len(sentences["score"]), model["beta"][0])
    for i, name in enumerate(model["inputs"]):
        value = sentences[name]
        z = z + model["beta"][i + 1] * (value - model["mean"][i]) / model["std"][i]
    return 1 / (1 + np.exp(-np.clip(z, -30, 30)))


def supported_sentences(sentences: dict[str, np.ndarray], p: np.ndarray, low: float, high: float) -> np.ndarray:
    verdict = sentences["verdict"]
    keep = (verdict == "supported") & sentences["has"] & (p >= low)
    keep |= (verdict == "supported") & ~sentences["has"]
    raised = np.isin(verdict, RAISE) & sentences["has"] & (p >= high)
    return keep | raised


def responses(sentences: dict[str, np.ndarray], p: np.ndarray, sup: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    ids = sentences["response"]
    first = np.r_[0, np.flatnonzero(np.diff(ids)) + 1]
    failed = np.add.reduceat((~sup).astype(int), first)
    shown = np.where(sentences["has"], p, sentences["score"])
    return (failed == 0).astype(int), np.minimum.reduceat(shown, first)


def pick(sentences: dict[str, np.ndarray], model: dict[str, Any]) -> tuple[float, float]:
    p = sentence_probability(model, sentences)
    cuts = np.unique(np.concatenate([[0.0], np.quantile(p[sentences["has"]], np.linspace(0, 1, CUT_STEPS)), [1.01]]))
    first = np.r_[0, np.flatnonzero(np.diff(sentences["response"])) + 1]
    labels, groups = sentences["label"][first], sentences["subset"][first]
    base = per_subset(labels, sentences["pred"][first].astype(float), groups)
    best = (0.0, 1.01, float(np.mean(list(base.values()))))
    for i, low in enumerate(cuts):
        for high in cuts[i:]:
            pred, _ = responses(sentences, p, supported_sentences(sentences, p, low, high))
            values = per_subset(labels, pred.astype(float), groups)
            if (
                min(values[k] - base[k] for k in base) >= -SUBSET_LOSS_TRAIN
                and np.mean(list(values.values())) > best[2]
            ):
                best = (float(low), float(high), float(np.mean(list(values.values()))))
    return best[0], best[1]


def per_subset(labels: np.ndarray, preds: np.ndarray, groups: np.ndarray) -> dict[str, float]:
    return {str(g): bacc(labels[groups == g], preds[groups == g], groups[groups == g]) for g in np.unique(groups)}


def take(sentences: dict[str, np.ndarray], mask: np.ndarray) -> dict[str, np.ndarray]:
    return {k: v[mask] for k, v in sentences.items()}


def to_model(fitted: dict[str, Any], low: float, high: float, backend: str) -> dict[str, Any]:
    names = fitted["inputs"]
    return {
        "format": FORMAT,
        "backend": backend,
        "inputs": names,
        "mean": [fitted["scale"][n][0] for n in names],
        "std": [fitted["scale"][n][1] for n in names],
        "beta": fitted["beta"],
        "t_low": low,
        "t_high": high,
    }


def fit_model(sentences: dict[str, np.ndarray], mask: np.ndarray, backend: str) -> dict[str, Any]:
    rows = reduce(sentences)
    row_mask = mask[np.r_[0, np.flatnonzero(np.diff(sentences["response"])) + 1]]
    fitted = fit(rows, row_mask)
    names = [n for n in fitted["inputs"] if n in INPUTS]
    model = to_model(fitted, 0.0, 1.01, backend)
    low, high = pick(take(sentences, mask), model)
    model["t_low"], model["t_high"] = low, high
    model["admitted"] = fitted["admitted"]
    model["penalty"] = fitted["penalty"]
    assert names == fitted["inputs"], "an input outside the product signals was admitted"
    return model


def evaluate(sentences: dict[str, np.ndarray], backend: str) -> dict[str, Any]:
    subsets = sentences["subset"]
    first = np.r_[0, np.flatnonzero(np.diff(sentences["response"])) + 1]
    labels, groups = sentences["label"][first], sentences["subset"][first]
    shown = np.zeros(len(first))
    pred = np.zeros(len(first), dtype=int)
    folds = {}
    for held in np.unique(subsets):
        mask = subsets != held
        model = fit_model(sentences, mask, backend)
        part = take(sentences, ~mask)
        p = sentence_probability(model, part)
        sup = supported_sentences(part, p, model["t_low"], model["t_high"])
        out, low = responses(part, p, sup)
        where = groups == held
        pred[where], shown[where] = out, low
        folds[str(held)] = {k: model[k] for k in ("inputs", "beta", "t_low", "t_high")}
    base = np.minimum.reduceat(np.where(sentences["has"], sentences["score"], 0.0), first)
    by_subset: dict[str, dict[str, Any]] = {}
    for subset in np.unique(groups):
        here = groups == subset
        ones = np.ones(int(here.sum()))
        by_subset[str(subset)] = {
            "claims": int(here.sum()),
            "auroc_score": auroc(labels[here], base[here], ones),
            "auroc_combined": auroc(labels[here], shown[here], ones),
            "bacc_product": bacc(labels[here], sentences["pred"][first][here].astype(float), groups[here]),
            "bacc_combined": bacc(labels[here], pred[here].astype(float), groups[here]),
        }
    means = {
        k: float(np.mean([e[k] for e in by_subset.values()]))
        for k in ("auroc_score", "auroc_combined", "bacc_product", "bacc_combined")
    }
    worst = min(float(e["bacc_combined"]) - float(e["bacc_product"]) for e in by_subset.values())
    return {
        "claims": len(labels),
        **means,
        "auroc_gain": means["auroc_combined"] - means["auroc_score"],
        "bacc_gain": means["bacc_combined"] - means["bacc_product"],
        "worst_subset_bacc_change": worst,
        "keep": bool(
            means["auroc_combined"] - means["auroc_score"] >= AUROC_GAIN
            and means["bacc_combined"] - means["bacc_product"] >= BACC_GAIN
            and worst >= -SUBSET_LOSS
        ),
        "subsets": by_subset,
        "folds": folds,
    }


def fit_markdown(result: dict[str, Any], model: dict[str, Any]) -> str:
    verdict = "Keep: the weights file is committed." if result["keep"] else "Stop: the weights file is not committed."
    lines = [
        "# Product combiner: leave-one-subset-out on LLM-AggreFact dev",
        "",
        (
            f"System `{result['system']}`, runs {', '.join(result['runs'])}, {result['claims']} claims. "
            "The test split was not read. Rule: `docs/prereg/2026-12-09-ship-combiner.md`."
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
            f"gain {100 * result['bacc_gain']:+.2f}; needed +{100 * BACC_GAIN:.1f}; worst subset "
            f"{100 * result['worst_subset_bacc_change']:+.2f} (allowed -2)."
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
        f"Gate admitted: {', '.join(model['admitted'])}. L2 penalty {model['penalty']}.",
        "",
        f"{coefficients}. Cuts: t_low {model['t_low']:.4f}, t_high {model['t_high']:.4f}.",
    ]
    return "\n".join(lines) + "\n"


def run_fit(args: argparse.Namespace) -> None:
    directories = [Path(d) for d in args.shards]
    heads = [json.loads(p.read_text(encoding="utf-8")) for d in directories for p in sorted(d.glob("*.json"))]
    if {h["split"] for h in heads} != {"dev"}:
        raise SystemExit("the rule is measured on dev only")
    sentences = load(directories, args.system)
    if not sentences["has"].any():
        raise SystemExit("the shards carry no emitted signals")
    result = {
        "system": args.system,
        "runs": sorted({h["run"]["id"] for h in heads}),
        **evaluate(sentences, args.backend),
    }
    model = fit_model(sentences, np.ones(len(sentences["label"]), dtype=bool), args.backend)
    result["model"] = model
    out = Path(args.out)
    out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    text = fit_markdown(result, model)
    out.with_suffix(".md").write_text(text, encoding="utf-8", newline="\n")
    print(text)
    if args.model_out:
        if not result["keep"]:
            raise SystemExit("the keep rule is not met; no weights file written")
        record = {k: v for k, v in model.items() if k not in ("admitted", "penalty")}
        Path(args.model_out).write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8", newline="\n")


def run_parity(args: argparse.Namespace) -> None:
    model = json.loads(Path(args.model).read_text(encoding="utf-8"))
    before = load([Path(d) for d in args.before], args.system)
    after = load([Path(d) for d in args.after], args.system)
    key = lambda s: list(zip(s["subset"], s["index"], strict=True))  # noqa: E731
    if key(before) != key(after):
        raise SystemExit("the two runs do not hold the same sentences in the same order")
    p = sentence_probability(model, before)
    sup = supported_sentences(before, p, model["t_low"], model["t_high"])
    shown = after["probability"]
    have = before["has"]
    delta = np.abs(np.round(p[have], 4) - shown[have])
    expected_pred, expected_score = responses(before, np.round(p, 4), sup)
    first = np.r_[0, np.flatnonzero(np.diff(before["response"])) + 1]
    got_pred = after["pred"][first]
    got_verdict = np.where(sup, "supported", "other")
    product_supported = after["verdict"] == "supported"
    labels, groups = after["label"][first], after["subset"][first]
    got_score = np.minimum.reduceat(np.where(after["has"], after["probability"], after["score"]), first)
    base_score = np.minimum.reduceat(np.where(before["has"], before["score"], 0.0), first)
    ones = np.ones(len(first))
    summary = {
        "sentences": len(p),
        "max_abs_probability_difference": float(delta.max()),
        "within_tolerance": bool(delta.max() <= PARITY_TOLERANCE),
        "verdict_disagreements": int((got_verdict != np.where(product_supported, "supported", "other")).sum()),
        "response_disagreements": int((expected_pred != got_pred).sum()),
        "bacc_before": bacc(labels, before["pred"][first].astype(float), groups),
        "bacc_after": bacc(labels, got_pred.astype(float), groups),
        "bacc_harness": bacc(labels, expected_pred.astype(float), groups),
        "auroc_before": float(
            np.mean([auroc(labels[groups == g], base_score[groups == g], ones[groups == g]) for g in np.unique(groups)])
        ),
        "auroc_after": float(
            np.mean([auroc(labels[groups == g], got_score[groups == g], ones[groups == g]) for g in np.unique(groups)])
        ),
        "tolerance": PARITY_TOLERANCE,
        "expected_score_agrees": float(np.abs(np.round(expected_score, 4) - got_score).max()),
    }
    Path(args.out).with_suffix(".json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8", newline="\n")
    lines = [
        "# Product combiner: parity and effect on LLM-AggreFact dev",
        "",
        "Run 1 is the product with signals emitted and no weights; run 2 carries the committed weights. Rule: `docs/prereg/2026-12-09-ship-combiner.md`.",
        "",
        f"- Sentences compared: {summary['sentences']}.",
        f"- Largest probability difference, product against the harness recomputation from the emitted signals: {summary['max_abs_probability_difference']:.2e} (tolerance {PARITY_TOLERANCE:.0e}); {'within' if summary['within_tolerance'] else 'OUTSIDE'} tolerance.",
        f"- Sentences whose supported/not verdict differs: {summary['verdict_disagreements']}; responses whose verdict differs: {summary['response_disagreements']}.",
        f"- Average BAcc: before {100 * summary['bacc_before']:.2f}, after {100 * summary['bacc_after']:.2f} (harness recomputation {100 * summary['bacc_harness']:.2f}).",
        f"- Average AUROC of the response score: before {summary['auroc_before']:.4f}, after {summary['auroc_after']:.4f}.",
    ]
    text = "\n".join(lines) + "\n"
    Path(args.out).with_suffix(".md").write_text(text, encoding="utf-8", newline="\n")
    print(text)


def main() -> None:
    parser = argparse.ArgumentParser(description="Fit the product combiner on dev run shards, or check its parity")
    sub = parser.add_subparsers(dest="command", required=True)
    fit_cmd = sub.add_parser("fit")
    fit_cmd.add_argument("--shards", nargs="+", required=True)
    fit_cmd.add_argument("--system", required=True)
    fit_cmd.add_argument("--backend", default="nli-deberta-v3-xsmall")
    fit_cmd.add_argument("--out", required=True)
    fit_cmd.add_argument("--model-out")
    fit_cmd.set_defaults(run=run_fit)
    parity = sub.add_parser("parity")
    parity.add_argument("--before", nargs="+", required=True)
    parity.add_argument("--after", nargs="+", required=True)
    parity.add_argument("--system", required=True)
    parity.add_argument("--model", required=True)
    parity.add_argument("--out", required=True)
    parity.set_defaults(run=run_parity)
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()

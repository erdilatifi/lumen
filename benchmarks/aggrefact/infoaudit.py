import argparse
import json
import math
import sys
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

from ablation import read

RESAMPLES = 1000
SEED = 0
BINS = 10
JOINT_BINS = 5
ADMIT_BITS = 0.005
TARGET_ACCURACY = 0.95
CURRENT = "score"


def binary_entropy(p: float) -> float:
    if p <= 0.0 or p >= 1.0:
        return 0.0
    return -p * math.log2(p) - (1 - p) * math.log2(1 - p)


def fano_error(conditional: float) -> float:
    if conditional >= 1.0:
        return 0.5
    low, high = 0.0, 0.5
    for _ in range(60):
        middle = (low + high) / 2
        if binary_entropy(middle) < conditional:
            low = middle
        else:
            high = middle
    return low


def entropy(table: np.ndarray) -> float:
    p = table[table > 0] / table.sum()
    return float(-(p * np.log2(p)).sum())


def bins(values: np.ndarray, count: int) -> np.ndarray:
    inner = np.quantile(values, [i / count for i in range(1, count)], method="lower")
    edges = np.unique(np.append(inner, values.min()))
    return np.searchsorted(edges, values, side="left")


def table(shape: tuple[int, ...], keys: tuple[np.ndarray, ...], weights: np.ndarray) -> np.ndarray:
    flat = np.ravel_multi_index(keys, shape)
    return np.bincount(flat, weights=weights, minlength=math.prod(shape)).reshape(shape)


def mutual_information(joint: np.ndarray, n: int) -> float:
    by_signal, by_label = joint.sum(axis=1), joint.sum(axis=0)
    plug_in = entropy(by_label) + entropy(by_signal) - entropy(joint)
    cells = np.count_nonzero(joint) - np.count_nonzero(by_signal) - np.count_nonzero(by_label) + 1
    corrected = plug_in - cells / (2 * n * math.log(2))
    return float(min(max(corrected, 0.0), entropy(by_label)))


def conditional_information(cube: np.ndarray, n: int) -> float:
    current_label = cube.sum(axis=1)
    current_new = cube.sum(axis=2)
    current = current_label.sum(axis=1)
    plug_in = entropy(current_label) + entropy(current_new) - entropy(cube) - entropy(current)
    cells = (
        np.count_nonzero(cube)
        - np.count_nonzero(current_new)
        - np.count_nonzero(current_label)
        + np.count_nonzero(current)
    )
    return float(max(plug_in - cells / (2 * n * math.log(2)), 0.0))


def auroc(labels: np.ndarray, values: np.ndarray, weights: np.ndarray) -> float | None:
    _, rank = np.unique(values, return_inverse=True)
    size = int(rank.max()) + 1
    positive = np.bincount(rank, weights=weights * (labels == 1), minlength=size)
    negative = np.bincount(rank, weights=weights * (labels == 0), minlength=size)
    if positive.sum() == 0 or negative.sum() == 0:
        return None
    below = np.cumsum(negative) - negative
    return float((positive * (below + negative / 2)).sum() / (positive.sum() * negative.sum()))


def balanced_weights(labels: np.ndarray, groups: np.ndarray) -> np.ndarray:
    weights = np.zeros(len(labels))
    names = np.unique(groups)
    for group in names:
        for label in (0, 1):
            cell = (groups == group) & (labels == label)
            if cell.any():
                weights[cell] = len(labels) / (2 * len(names) * cell.sum())
    return weights


def resamples(labels: np.ndarray, groups: np.ndarray, rounds: int, seed: int) -> list[np.ndarray]:
    rng = np.random.default_rng(seed)
    strata = [np.flatnonzero((groups == g) & (labels == y)) for g in np.unique(groups) for y in (0, 1)]
    strata = [s for s in strata if len(s)]
    return [np.concatenate([s[rng.integers(0, len(s), len(s))] for s in strata]) for _ in range(rounds)]


def interval(draws: list[float], estimate: float, recentre: bool) -> list[float]:
    values = np.array(draws)
    if recentre:
        values = values - (values.mean() - estimate)
    low, high = np.quantile(values, [0.025, 0.975])
    return [float(low), float(high)]


def lr_curve(values: np.ndarray, labels: np.ndarray, weights: np.ndarray) -> list[dict[str, float]]:
    ids = bins(values, BINS)
    size = int(ids.max()) + 1
    joint = table((size, 2), (ids, labels), weights)
    totals = joint.sum(axis=0)
    curve = []
    for i in range(size):
        if joint[i].sum() == 0:
            continue
        unsupported = (joint[i, 0] + 0.5) / (totals[0] + 0.5 * size)
        supported = (joint[i, 1] + 0.5) / (totals[1] + 0.5 * size)
        members = values[ids == i]
        curve.append(
            {
                "from": float(members.min()),
                "to": float(members.max()),
                "claims": len(members),
                "lr_unsupported": float(unsupported / supported),
            }
        )
    return curve


def audit_signal(
    values: np.ndarray,
    labels: np.ndarray,
    weights: np.ndarray,
    draws: list[np.ndarray],
    current: np.ndarray | None,
) -> dict[str, Any]:
    n = len(labels)
    ids = bins(values, BINS)
    shape = (int(ids.max()) + 1, 2)
    information = mutual_information(table(shape, (ids, labels), weights), n)
    label_entropy = entropy(np.bincount(labels, weights=weights, minlength=2))
    ranked = auroc(labels, values, weights)
    out: dict[str, Any] = {
        "auroc": ranked,
        "information_bits": information,
        "label_entropy_bits": label_entropy,
        "conditional_entropy_bits": label_entropy - information,
        "fano_error": fano_error(label_entropy - information),
        "lr_curve": lr_curve(values, labels, weights),
    }
    information_draws = [mutual_information(table(shape, (ids[d], labels[d]), weights[d]), n) for d in draws]
    out["information_ci95"] = interval(information_draws, information, recentre=True)
    if ranked is not None:
        ranked_draws = [auroc(labels[d], values[d], weights[d]) for d in draws]
        out["auroc_ci95"] = interval([a for a in ranked_draws if a is not None], ranked, recentre=False)
    if current is not None:
        old, new = bins(current, JOINT_BINS), bins(values, JOINT_BINS)
        cube_shape = (int(old.max()) + 1, int(new.max()) + 1, 2)
        added = conditional_information(table(cube_shape, (old, new, labels), weights), n)
        added_draws = [
            conditional_information(table(cube_shape, (old[d], new[d], labels[d]), weights[d]), n) for d in draws
        ]
        bounds = interval(added_draws, added, recentre=True)
        out["added_bits"] = added
        out["added_ci95"] = bounds
        out["admitted"] = bounds[0] > ADMIT_BITS
    return out


def signals_of(record: dict[str, Any], system: str) -> dict[str, float] | None:
    entry = record["systems"].get(system)
    if not entry or entry.get("error") or entry.get("score") is None:
        return None
    out = {CURRENT: float(entry["score"])}
    sentences = entry.get("sentences")
    if sentences:
        out["sentences"] = float(len(sentences))
        if all("evidence_scores" in s for s in sentences):
            best = [max(s["evidence_scores"], default=0.0) for s in sentences]
            every = [v for s in sentences for v in s["evidence_scores"]]
            out["evidence_best_min"] = float(min(best))
            out["evidence_mean"] = float(sum(every) / len(every)) if every else 0.0
            out["evidence_count"] = float(len(every))
    for name in ("claim_chars", "doc_chars"):
        if name in record:
            out[name] = float(record[name])
    out.update(entry.get("signals", {}))
    return out


def audit(
    subsets: dict[str, dict[int, dict[str, Any]]], system: str, rounds: int = RESAMPLES, seed: int = SEED
) -> dict[str, Any]:
    groups_list, labels_list, rows, skipped = [], [], [], 0
    for subset, by_index in sorted(subsets.items()):
        for _, record in sorted(by_index.items()):
            found = signals_of(record, system)
            if found is None:
                skipped += 1
                continue
            groups_list.append(subset)
            labels_list.append(int(record["label"]))
            rows.append(found)
    if not rows:
        raise SystemExit(f"no scored claims for {system}")
    groups, labels = np.array(groups_list), np.array(labels_list)
    names = sorted(set.intersection(*(set(r) for r in rows)), key=lambda s: (s != CURRENT, s))
    columns = {name: np.array([r[name] for r in rows]) for name in names}

    def scope(chosen: np.ndarray) -> dict[str, Any]:
        part_labels, part_groups = labels[chosen], groups[chosen]
        weights = balanced_weights(part_labels, part_groups)
        draws = resamples(part_labels, part_groups, rounds, seed)
        return {
            "claims": len(part_labels),
            "supported": int(part_labels.sum()),
            "signals": {
                name: audit_signal(
                    columns[name][chosen],
                    part_labels,
                    weights,
                    draws,
                    None if name == CURRENT else columns[CURRENT][chosen],
                )
                for name in names
            },
        }

    pooled = scope(np.arange(len(labels)))
    per_subset = {str(g): scope(np.flatnonzero(groups == g)) for g in np.unique(groups)}
    conditional = pooled["signals"][CURRENT]["conditional_entropy_bits"]
    allowed = binary_entropy(1 - TARGET_ACCURACY)
    mean_conditional = float(np.mean([s["signals"][CURRENT]["conditional_entropy_bits"] for s in per_subset.values()]))
    return {
        "system": system,
        "resamples": rounds,
        "seed": seed,
        "skipped": skipped,
        "headline": {
            "conditional_entropy_bits": conditional,
            "fano_error": pooled["signals"][CURRENT]["fano_error"],
            "allowed_bits_at_target": allowed,
            "target_accuracy": TARGET_ACCURACY,
            "gap_bits": conditional - allowed,
            "subset_mean_conditional_entropy_bits": mean_conditional,
        },
        "pooled": pooled,
        "subsets": per_subset,
    }


def span(values: list[float] | None, digits: int = 3) -> str:
    return "" if values is None else f"{values[0]:.{digits}f} to {values[1]:.{digits}f}"


def number(value: float | None, digits: int = 3) -> str:
    return "" if value is None else f"{value:.{digits}f}"


def markdown(result: dict[str, Any]) -> str:
    head = result["headline"]
    pooled = result["pooled"]
    lines = [
        f"# Information audit on LLM-AggreFact {result['split']}",
        "",
        f"System `{result['system']}`, run {', '.join(result['runs'])}, commit {', '.join(result['commits'])}. "
        f"{pooled['claims']} claims scored, {result['skipped']} skipped.",
        "",
        "Every figure weights the two classes equally inside each subset and the subsets equally, so H(Y) is 1 bit "
        "and the error is a balanced error. Information is a plug-in estimate on quantile bins with the "
        f"Miller-Madow correction. Intervals use {result['resamples']} resamples stratified by subset and class "
        f"(seed {result['seed']}); information intervals are shifted by the bootstrap bias. A signal is admitted "
        f"when the lower bound of the information it adds to the score is above {ADMIT_BITS} bits.",
        "",
        "## The M57 score",
        "",
        "| quantity | value |",
        "| --- | ---: |",
        f"| H(Y \\| S), pooled | {head['conditional_entropy_bits']:.3f} bits |",
        f"| H(Y \\| S), mean of subsets | {head['subset_mean_conditional_entropy_bits']:.3f} bits |",
        f"| Fano bound on balanced error, pooled | at least {100 * head['fano_error']:.1f}% |",
        f"| H(Y \\| S) allowed at {100 * head['target_accuracy']:.0f}% | {head['allowed_bits_at_target']:.3f} bits |",
        f"| gap to close | {head['gap_bits']:.3f} bits |",
        "",
        "The bound holds for rules that read the score through its 10 quantile bins.",
        "",
        "## Signals, pooled",
        "",
        "claim_chars and doc_chars are covariates, not evidence about support. Where one passes the gate it says "
        "that how the score reads varies with length.",
        "",
        "| signal | AUROC | 95% CI | I(Y;S) bits | 95% CI | added bits | 95% CI | admitted |",
        "| --- | ---: | --- | ---: | --- | ---: | --- | --- |",
    ]
    for name, entry in pooled["signals"].items():
        admitted = {True: "yes", False: "no", None: ""}[entry.get("admitted")]
        lines.append(
            f"| {name} | {number(entry['auroc'])} | {span(entry.get('auroc_ci95'))} "
            f"| {entry['information_bits']:.4f} | {span(entry['information_ci95'], 4)} "
            f"| {number(entry.get('added_bits'), 4)} | {span(entry.get('added_ci95'), 4)} | {admitted} |"
        )
    lines += [
        "",
        "## The score by subset",
        "",
        "| subset | claims | supported | AUROC | 95% CI | I(Y;S) bits | H(Y\\|S) bits | Fano error % |",
        "| --- | ---: | ---: | ---: | --- | ---: | ---: | ---: |",
    ]
    for subset, part in result["subsets"].items():
        entry = part["signals"][CURRENT]
        lines.append(
            f"| {subset} | {part['claims']} | {part['supported']} | {number(entry['auroc'])} "
            f"| {span(entry.get('auroc_ci95'))} | {entry['information_bits']:.3f} "
            f"| {entry['conditional_entropy_bits']:.3f} | {100 * entry['fano_error']:.1f} |"
        )
    lines += [
        "",
        "## Likelihood ratio of the score, pooled",
        "",
        "| score from | to | claims | LR(unsupported) |",
        "| ---: | ---: | ---: | ---: |",
    ]
    for row in pooled["signals"][CURRENT]["lr_curve"]:
        lines.append(f"| {row['from']:.4f} | {row['to']:.4f} | {row['claims']} | {row['lr_unsupported']:.2f} |")
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description="Measure the label information carried by AggreFact signals")
    parser.add_argument("--shards", nargs="+", required=True)
    parser.add_argument("--system", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    directories = [Path(d) for d in args.shards]
    heads = [json.loads(p.read_text(encoding="utf-8")) for d in directories for p in sorted(d.glob("*.json"))]
    splits = {h["split"] for h in heads}
    if splits != {"dev"}:
        raise SystemExit(f"signals are chosen on dev only, got {sorted(splits)}")
    result = {
        "split": "dev",
        "runs": sorted({h["run"]["id"] for h in heads}),
        "commits": sorted(
            {h["systems"][args.system].get("commit", "unknown") for h in heads if args.system in h["systems"]}
        ),
        **audit(read(directories), args.system),
    }
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    out.with_suffix(".md").write_text(markdown(result), encoding="utf-8", newline="\n")
    print(markdown(result))


if __name__ == "__main__":
    main()

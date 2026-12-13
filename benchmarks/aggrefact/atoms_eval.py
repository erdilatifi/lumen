import argparse
import json
import sys
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

from ablation import read
from absence_eval import bacc, split
from cover_eval import areas, mean
from infoaudit import audit, balanced_weights

SEED = 0
RESAMPLES = 1000
GAIN = 0.005
P50_LIMIT_MS = 730.0
CLIP = 1e-4
RIDGE = 1e-3
NOISY = "noisy-AND"
SIMPLE = {"min": np.min, "product": np.prod, "mean": np.mean}


def logit(p: np.ndarray) -> np.ndarray:
    p = np.clip(p, CLIP, 1 - CLIP)
    return np.log(p / (1 - p))


def features(ps: np.ndarray) -> list[float]:
    values = logit(ps)
    return [1.0, float(values.min()), float(values.mean()), float(np.log(len(values)))]


def logistic(x: np.ndarray, y: np.ndarray, weights: np.ndarray, rounds: int = 100) -> np.ndarray:
    beta = np.zeros(x.shape[1])
    penalty = RIDGE * np.diag([0.0] + [1.0] * (x.shape[1] - 1))
    for _ in range(rounds):
        p = 1 / (1 + np.exp(-np.clip(x @ beta, -30, 30)))
        gradient = x.T @ (weights * (p - y)) + penalty @ beta
        hessian = (x * (weights * p * (1 - p))[:, None]).T @ x + penalty + 1e-9 * np.eye(len(beta))
        step = np.linalg.solve(hessian, gradient)
        beta = beta - step
        if np.abs(step).max() < 1e-8:
            break
    return beta


def predict_noisy(beta: np.ndarray, ps: np.ndarray) -> float:
    return float(1 / (1 + np.exp(-np.dot(beta, features(ps)))))


def rows_of(subsets: dict[str, dict[int, dict[str, Any]]], system: str) -> dict[str, Any]:
    out: dict[str, list[Any]] = {
        k: [] for k in ("subset", "label", "pred", "score", "m", "ps", "covered", "base_ms", "atom_ms", "record")
    }
    for subset, by_index in sorted(subsets.items()):
        for _, record in sorted(by_index.items()):
            entry = record["systems"].get(system)
            if not entry or entry.get("error") or entry.get("score") is None:
                continue
            parts = entry.get("atoms")
            score = float(entry["score"])
            base_ms = float(entry["ms"]) - sum(entry["signal_ms"].values())
            out["subset"].append(subset)
            out["label"].append(int(record["label"]))
            out["pred"].append(int(entry["pred"]))
            out["score"].append(score)
            out["m"].append(int(entry["signals"]["atom_m"]))
            out["ps"].append(np.array([a["p"] for a in parts] if parts else [score]))
            out["covered"].append(np.array([max(a["p"], a["cover"]) for a in parts] if parts else [score]))
            out["base_ms"].append(base_ms)
            out["atom_ms"].append(sum(a["ms"] for a in parts) if parts else base_ms)
            out["record"].append((subset, record))
    return {k: (v if k in ("ps", "covered", "record") else np.array(v)) for k, v in out.items()}


def best_cut(rows: dict[str, Any], values: np.ndarray, fit: np.ndarray, atomised: np.ndarray) -> float:
    chosen = fit & atomised
    cuts = np.unique(np.append(np.quantile(values[chosen], np.linspace(0, 1, 201)), [0.5, 1.01]))
    gains = [
        bacc(
            rows["label"][fit],
            np.where(atomised, values >= cut, rows["pred"]).astype(float)[fit],
            rows["subset"][fit],
        )
        for cut in cuts
    ]
    return float(cuts[int(np.argmax(gains))])


def evaluate(rows: dict[str, Any], rounds: int = RESAMPLES) -> dict[str, Any]:
    labels, subsets, base = rows["label"], rows["subset"], rows["score"]
    fit = split(subsets)
    held = ~fit
    atomised = np.array([len(p) > 1 for p in rows["ps"]])
    scores: dict[str, np.ndarray] = {"baseline": base, "control": base}
    betas = {}
    for suffix, key in (("", "ps"), (" with cover", "covered")):
        x = np.array([features(p) for p in rows[key]])
        beta = logistic(x[fit], labels[fit], balanced_weights(labels[fit], subsets[fit]))
        betas[NOISY + suffix] = [float(b) for b in beta]
        scores[NOISY + suffix] = np.array([predict_noisy(beta, p) for p in rows[key]])
        for name, how in SIMPLE.items():
            scores[name + suffix] = np.where(atomised, [float(how(p)) for p in rows[key]], base)
    cuts = {name: best_cut(rows, values, fit, atomised) for name, values in scores.items() if name != "baseline"}
    preds = {"baseline": rows["pred"].astype(float)}
    for name, cut in cuts.items():
        preds[name] = np.where(atomised, scores[name] >= cut, rows["pred"]).astype(float)
    measured = {
        name: {
            "bacc": bacc(labels[held], preds[name][held], subsets[held]),
            "auroc": mean(areas(labels[held], scores[name][held], subsets[held])),
        }
        for name in preds
    }
    reference = max(("baseline", "control"), key=lambda n: measured[n]["bacc"])
    rng = np.random.default_rng(SEED)
    strata = [np.flatnonzero(held & (subsets == s) & (labels == y)) for s in np.unique(subsets) for y in (0, 1)]
    strata = [s for s in strata if len(s)]
    draws = []
    for _ in range(rounds):
        d = np.concatenate([s[rng.integers(0, len(s), len(s))] for s in strata])
        draws.append(bacc(labels[d], preds[NOISY][d], subsets[d]) - bacc(labels[d], preds[reference][d], subsets[d]))
    by_subset = {}
    area = {name: areas(labels[held], values[held], subsets[held]) for name, values in scores.items()}
    for s in np.unique(subsets):
        here = held & (subsets == s)
        every = subsets == s
        by_subset[str(s)] = {
            "claims": int(here.sum()),
            "atomised_share": float(atomised[every].mean()),
            "over_cap_share": float((rows["m"][every] > 6).mean()),
            "bacc": {n: bacc(labels[here], p[here], subsets[here]) for n, p in preds.items()},
            "auroc": {n: area[n][str(s)] for n in preds},
        }
    return {
        "claims": len(labels),
        "dev_b_claims": int(held.sum()),
        "atomised_share": float(atomised.mean()),
        "seed": SEED,
        "resamples": rounds,
        "betas": betas,
        "cuts": cuts,
        "dev_b": measured,
        "reference": reference,
        "bacc_gain": measured[NOISY]["bacc"] - measured[reference]["bacc"],
        "bacc_gain_ci95": [float(v) for v in np.quantile(draws, [0.025, 0.975])],
        "auroc_gain": measured[NOISY]["auroc"] - measured["baseline"]["auroc"],
        "latency_ms": {
            "baseline p50": float(np.median(rows["base_ms"])),
            "atoms p50": float(np.median(rows["atom_ms"])),
            "atoms p50, atomised claims": float(np.median(rows["atom_ms"][atomised])),
        },
        "subsets": by_subset,
    }


def admission(rows: dict[str, Any], beta: list[float], system: str) -> dict[str, Any]:
    held = ~split(rows["subset"])
    kept: dict[str, dict[int, dict[str, Any]]] = {}
    for index, (subset, record) in enumerate(rows["record"]):
        if held[index]:
            entry = record["systems"][system]
            value = predict_noisy(np.array(beta), rows["ps"][index])
            signals = {"noisy_and": value}
            kept.setdefault(subset, {})[record["i"]] = {**record, "systems": {system: {**entry, "signals": signals}}}
    return audit(kept, system)["pooled"]["signals"]["noisy_and"]


def agreement(swaps: dict[str, Any], beta: list[float], cut: float) -> dict[str, int]:
    def held(row: dict[str, Any]) -> bool:
        if not row["atoms"]:
            return bool(row["pred"])
        return predict_noisy(np.array(beta), np.array([a["p"] for a in row["atoms"]])) >= cut

    return {
        "claims": len(swaps["rows"]),
        "baseline": sum((r["label"] == "supported") == bool(r["pred"]) for r in swaps["rows"]),
        "atoms": sum((r["label"] == "supported") == held(r) for r in swaps["rows"]),
    }


def judge(result: dict[str, Any]) -> dict[str, Any]:
    gain, area = result["bacc_gain"], result["auroc_gain"]
    checks = {
        "M57 keep rule, gain": bool(gain >= GAIN or (area >= GAIN and gain >= 0)),
        "p50 below 0.73 s": bool(result["latency_ms"]["atoms p50"] < P50_LIMIT_MS),
        "admission": bool(result["admission"]["admitted"]),
        "swaps": bool(result["swaps"]["atoms"] >= result["swaps"]["baseline"]),
    }
    return {"checks": checks, "go": all(checks.values())}


def markdown(result: dict[str, Any], rule: str) -> str:
    failed = [name for name, ok in result["decision"]["checks"].items() if not ok]
    verdict = "Go: port to Rust." if result["decision"]["go"] else f"Stop: no Rust port. Failed: {', '.join(failed)}."
    low, high = result["bacc_gain_ci95"]
    added_low, added_high = result["admission"]["added_ci95"]
    names = list(result["dev_b"])
    lines = [
        rule.split("## Result")[0].rstrip(),
        "",
        "## Result",
        "",
        f"{verdict} Run {', '.join(result['runs'])}, harness commit {', '.join(result['harness'])}, "
        f"{result['claims']} claims, {result['dev_b_claims']} in dev-B, "
        f"{100 * result['atomised_share']:.1f}% with 2 to 6 atoms.",
        "",
        "| check | passed |",
        "| --- | --- |",
        *[f"| {name} | {'yes' if ok else 'no'} |" for name, ok in result["decision"]["checks"].items()],
        "",
        f"- Noisy-AND against {result['reference']} on dev-B: BAcc {100 * result['bacc_gain']:+.2f} points "
        f"(95% bootstrap {100 * low:+.2f} to {100 * high:+.2f}); AUROC against baseline {result['auroc_gain']:+.4f}.",
        f"- I(Y; noisy_and \\| baseline score), dev-B: {result['admission']['added_bits']:.4f} bits "
        f"(95% {added_low:.4f} to {added_high:.4f}).",
        *[f"- Latency, {name}: {value:.0f} ms." for name, value in result["latency_ms"].items()],
        f"- Swaps: baseline {result['swaps']['baseline']} of {result['swaps']['claims']}, "
        f"noisy-AND {result['swaps']['atoms']}.",
        "",
        "## Aggregations on dev-B",
        "",
        "| aggregation | BAcc | AUROC |",
        "| --- | ---: | ---: |",
        *[f"| {n} | {100 * result['dev_b'][n]['bacc']:.2f} | {result['dev_b'][n]['auroc']:.4f} |" for n in names],
        "",
        "## By subset, dev-B",
        "",
        "BAcc, then AUROC. Shares are over all dev claims of the subset.",
        "",
        "| subset | claims | atomised % | over 6 atoms % | baseline | control | min | product | mean | noisy-AND |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    shown = ("baseline", "control", "min", "product", "mean", NOISY)
    for subset, e in result["subsets"].items():
        cells = [f"{100 * e['bacc'][n]:.1f} / {e['auroc'][n]:.3f}" for n in shown]
        lines.append(
            f"| {subset} | {e['claims']} | {100 * e['atomised_share']:.1f} | {100 * e['over_cap_share']:.1f} | "
            + " | ".join(cells)
            + " |"
        )
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description="Apply the stage 3 rule to AggreFact dev probe shards")
    parser.add_argument("--shards", nargs="+", required=True)
    parser.add_argument("--system", required=True)
    parser.add_argument("--swaps", required=True, help="cover_swaps JSON of --signal atom")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    directories = [Path(d) for d in args.shards]
    heads = [json.loads(p.read_text(encoding="utf-8")) for d in directories for p in sorted(d.glob("*.json"))]
    if {h["split"] for h in heads} != {"dev"}:
        raise SystemExit("the rule is measured on dev only")
    rows = rows_of(read(directories), args.system)
    swaps = json.loads(Path(args.swaps).read_text(encoding="utf-8"))
    result = {
        "system": args.system,
        "runs": sorted({h["run"]["id"] for h in heads}),
        "harness": sorted({h["run"]["commit"] for h in heads}),
        **evaluate(rows),
    }
    result["admission"] = admission(rows, result["betas"][NOISY], args.system)
    result["swaps"] = agreement(swaps, result["betas"][NOISY], result["cuts"][NOISY])
    result["decision"] = judge(result)
    out = Path(args.out)
    text = markdown(result, out.with_suffix(".md").read_text(encoding="utf-8"))
    out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    out.with_suffix(".md").write_text(text, encoding="utf-8", newline="\n")
    print(text)


if __name__ == "__main__":
    main()

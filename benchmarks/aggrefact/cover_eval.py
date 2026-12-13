import argparse
import json
import sys
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

from ablation import read
from absence_eval import bacc
from infoaudit import ADMIT_BITS, auroc

SEED = 0
RESAMPLES = 1000
BACC_GAIN = 0.005
AUROC_GAIN = 0.005
P50_LIMIT_MS = 730.0
SUMMARISATION = ("AggreFact-CNN", "AggreFact-XSum", "TofuEval-MediaS", "TofuEval-MeetB")


def rows_of(subsets: dict[str, dict[int, dict[str, Any]]], system: str, signal: str = "cover") -> dict[str, np.ndarray]:
    keys = ("subset", "label", "pred", "score", "cover", "cover_pred", "m57_ms", "cover_ms")
    out: dict[str, list[Any]] = {k: [] for k in keys}
    for subset, by_index in sorted(subsets.items()):
        for _, record in sorted(by_index.items()):
            entry = record["systems"].get(system)
            if not entry or entry.get("error") or entry.get("score") is None:
                continue
            out["subset"].append(subset)
            out["label"].append(int(record["label"]))
            out["pred"].append(int(entry["pred"]))
            out["score"].append(float(entry["score"]))
            out["cover"].append(float(entry["signals"][f"{signal}_score"]))
            out["cover_pred"].append(int(entry["signals"][f"{signal}_supported"]))
            out["m57_ms"].append(float(entry["ms"]) - sum(entry["signal_ms"].values()))
            out["cover_ms"].append(float(entry["signal_ms"][f"{signal}_score"]))
    return {k: np.array(v) for k, v in out.items()}


def areas(labels: np.ndarray, values: np.ndarray, subsets: np.ndarray) -> dict[str, float]:
    return {
        str(s): float(auroc(labels[subsets == s], values[subsets == s], np.ones(int((subsets == s).sum()))))
        for s in np.unique(subsets)
    }


def mean(values: dict[str, float]) -> float:
    return float(np.mean(list(values.values())))


def evaluate(rows: dict[str, np.ndarray], rounds: int = RESAMPLES) -> dict[str, Any]:
    labels, subsets, score = rows["label"], rows["subset"], rows["score"]
    combined = np.maximum(score, rows["cover"])
    preds = {
        "M57": rows["pred"].astype(float),
        "M57 or cover": np.maximum(rows["pred"], rows["cover_pred"]).astype(float),
    }
    first, second = preds["M57 or cover"], preds["M57"]
    rng = np.random.default_rng(SEED)
    strata = [np.flatnonzero((subsets == s) & (labels == y)) for s in np.unique(subsets) for y in (0, 1)]
    strata = [s for s in strata if len(s)]
    auroc_draws, bacc_draws = [], []
    for _ in range(rounds):
        d = np.concatenate([s[rng.integers(0, len(s), len(s))] for s in strata])
        auroc_draws.append(
            mean(areas(labels[d], combined[d], subsets[d])) - mean(areas(labels[d], score[d], subsets[d]))
        )
        bacc_draws.append(bacc(labels[d], first[d], subsets[d]) - bacc(labels[d], second[d], subsets[d]))
    columns = {"M57": score, "cover": rows["cover"], "max": combined}
    per_subset = {name: areas(labels, values, subsets) for name, values in columns.items()}
    by_subset = {}
    for s in np.unique(subsets):
        here = subsets == s
        by_subset[str(s)] = {
            "claims": int(here.sum()),
            **{f"auroc_{name}": values[str(s)] for name, values in per_subset.items()},
            **{f"bacc_{name}": bacc(labels[here], pred[here], subsets[here]) for name, pred in preds.items()},
        }
    overall = {name: mean(values) for name, values in per_subset.items()}
    summarisation = {
        name: float(np.mean([values[s] for s in SUMMARISATION if s in values] or [np.nan]))
        for name, values in per_subset.items()
    }
    latency = {
        "M57 p50": float(np.median(rows["m57_ms"])),
        "cover call p50": float(np.median(rows["cover_ms"])),
        "M57 plus cover p50": float(np.median(rows["m57_ms"] + rows["cover_ms"])),
    }
    return {
        "seed": SEED,
        "resamples": rounds,
        "claims": len(labels),
        "auroc": overall,
        "auroc_summarisation": summarisation,
        "auroc_gain": overall["max"] - overall["M57"],
        "auroc_gain_ci95": [float(v) for v in np.quantile(auroc_draws, [0.025, 0.975])],
        "bacc": {name: bacc(labels, pred, subsets) for name, pred in preds.items()},
        "bacc_gain": bacc(labels, first, subsets) - bacc(labels, second, subsets),
        "bacc_gain_ci95": [float(v) for v in np.quantile(bacc_draws, [0.025, 0.975])],
        "supported_kept": {name: float(pred[labels == 1].mean()) for name, pred in preds.items()},
        "unsupported_caught": {name: float(1 - pred[labels == 0].mean()) for name, pred in preds.items()},
        "latency_ms": latency,
        "subsets": by_subset,
    }


def judge(result: dict[str, Any], audit: dict[str, Any], swaps: dict[str, Any]) -> dict[str, Any]:
    gain, area = result["bacc_gain"], result["auroc_gain"]
    checks = {
        "M57 keep rule, gain": bool(gain >= BACC_GAIN or (area >= AUROC_GAIN and gain >= 0)),
        "M57 keep rule, p50": bool(result["latency_ms"]["M57 plus cover p50"] < P50_LIMIT_MS),
        "admission": bool(audit["pooled"]["signals"]["cover_score"]["admitted"]),
        "swaps": bool(swaps["combined_agreement"] >= swaps["required"]),
    }
    return {"checks": checks, "go": all(checks.values())}


def judge_gated(result: dict[str, Any], audit: dict[str, Any], swaps: dict[str, Any]) -> dict[str, Any]:
    leaked = [r["id"] for r in swaps["rows"] if r["label"] != "supported" and r["cover"] and not r["m57"]]
    w085 = next(r for r in swaps["rows"] if r["id"] == "w085")
    checks = {
        "BAcc gain at least +0.5": bool(result["bacc_gain"] >= BACC_GAIN),
        "admission": bool(audit["pooled"]["signals"]["gated_score"]["admitted"]),
        "p50 below 0.73 s": bool(result["latency_ms"]["M57 plus cover p50"] < P50_LIMIT_MS),
        "swaps": not leaked
        and swaps["combined_agreement"] >= swaps["m57_agreement"]
        and not (w085["m57"] or w085["cover"]),
    }
    return {"checks": checks, "go": all(checks.values())}


def gated_markdown(result: dict[str, Any], audit: dict[str, Any], swaps: dict[str, Any], rule: str) -> str:
    signal = audit["pooled"]["signals"]["gated_score"]
    low, high = signal["added_ci95"]
    failed = [name for name, ok in result["decision"]["checks"].items() if not ok]
    verdict = "Go: port to Rust." if result["decision"]["go"] else f"Stop: no Rust port. Failed: {', '.join(failed)}."
    b, a = result["bacc_gain_ci95"], result["auroc_gain_ci95"]
    lines = [
        rule.split("## Result")[0].rstrip(),
        "",
        "## Result",
        "",
        f"{verdict} Run {', '.join(result['runs'])}, harness commit {', '.join(result['harness'])}, "
        f"{result['claims']} claims.",
        "",
        "| check | passed |",
        "| --- | --- |",
        *[f"| {name} | {'yes' if ok else 'no'} |" for name, ok in result["decision"]["checks"].items()],
        "",
        f"- BAcc: M57 {100 * result['bacc']['M57']:.2f}, gated {100 * result['bacc']['M57 or cover']:.2f}; "
        f"gain {100 * result['bacc_gain']:+.2f} points (95% bootstrap {100 * b[0]:+.2f} to {100 * b[1]:+.2f}).",
        f"- AUROC, mean of subsets: M57 {result['auroc']['M57']:.4f}, gated {result['auroc']['max']:.4f}; "
        f"gain {result['auroc_gain']:+.4f} (95% {a[0]:+.4f} to {a[1]:+.4f}).",
        f"- I(Y; gated_score \\| M57 score): {signal['added_bits']:.4f} bits (95% {low:.4f} to {high:.4f}).",
        *[f"- Latency, {name}: {value:.0f} ms." for name, value in result["latency_ms"].items()],
        f"- Claims with at least one cover call: {100 * result['gated_share']:.1f}%.",
        f"- Swaps: M57 {swaps['m57_agreement']} of {swaps['claims']}, gated {swaps['combined_agreement']}.",
        "",
        "| subset | claims | AUROC M57 | AUROC gated | BAcc M57 | BAcc gated |",
        "| --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for name, e in result["subsets"].items():
        lines.append(
            f"| {name} | {e['claims']} | {e['auroc_M57']:.3f} | {e['auroc_max']:.3f} "
            f"| {100 * e['bacc_M57']:.1f} | {100 * e['bacc_M57 or cover']:.1f} |"
        )
    return "\n".join(lines) + "\n"


def markdown(result: dict[str, Any], audit: dict[str, Any], swaps: dict[str, Any]) -> str:
    signal = audit["pooled"]["signals"]["cover_score"]
    low, high = signal["added_ci95"]
    failed = [name for name, ok in result["decision"]["checks"].items() if not ok]
    verdict = (
        "Go: port the set-cover premise to Rust."
        if result["decision"]["go"]
        else (f"Stop: no Rust port. Failed: {', '.join(failed)}.")
    )
    a, b = result["auroc_gain_ci95"], result["bacc_gain_ci95"]
    lines = [
        "# Grounding stage 2: set-cover premise on LLM-AggreFact dev",
        "",
        f"System `{result['system']}`, run {', '.join(result['runs'])}, harness commit {', '.join(result['harness'])}. "
        f"{result['claims']} claims. The test split was not read.",
        "",
        "## Verdict",
        "",
        verdict,
        "",
        "| rule | passed |",
        "| --- | --- |",
        *[f"| {name} | {'yes' if ok else 'no'} |" for name, ok in result["decision"]["checks"].items()],
        "",
        "## Pooled",
        "",
        f"- AUROC, mean of subsets: M57 {result['auroc']['M57']:.4f}, cover alone {result['auroc']['cover']:.4f}, "
        f"max {result['auroc']['max']:.4f}; gain {result['auroc_gain']:+.4f} "
        f"(95% bootstrap {a[0]:+.4f} to {a[1]:+.4f}).",
        f"- AUROC, mean of the four summarisation subsets: M57 {result['auroc_summarisation']['M57']:.4f}, "
        f"max {result['auroc_summarisation']['max']:.4f}.",
        f"- BAcc: M57 {100 * result['bacc']['M57']:.2f}, M57 or cover {100 * result['bacc']['M57 or cover']:.2f}; "
        f"gain {100 * result['bacc_gain']:+.2f} points (95% bootstrap {100 * b[0]:+.2f} to {100 * b[1]:+.2f}).",
        *[
            f"- {name}: supported kept {100 * result['supported_kept'][name]:.1f}%, "
            f"unsupported caught {100 * result['unsupported_caught'][name]:.1f}%."
            for name in ("M57", "M57 or cover")
        ],
        f"- I(Y; cover_score \\| M57 score): {signal['added_bits']:.4f} bits (95% {low:.4f} to {high:.4f}); "
        f"admission needs a lower bound above {ADMIT_BITS}.",
        *[f"- Latency, {name}: {value:.0f} ms." for name, value in result["latency_ms"].items()],
        "- Latency is measured with the cover call on every claim, so it bounds the gated path from above.",
        f"- Swaps (run {swaps['run']}): M57 {swaps['m57_agreement']} of {swaps['claims']}, "
        f"M57 or cover {swaps['combined_agreement']} of {swaps['claims']}; required {swaps['required']}.",
        *[
            f"- Swaps claim {r['id']} ({r['construction']}) passes only through the cover premise: "
            f"score {r['score']:.3f}, cover_score {r['cover_score']:.3f}."
            for r in swaps.get("rows", [])
            if r["label"] != "supported" and r["cover"] and not r["m57"]
        ],
        "",
        "## By subset",
        "",
        "| subset | claims | AUROC M57 | AUROC cover | AUROC max | BAcc M57 | BAcc M57 or cover |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for name, e in result["subsets"].items():
        lines.append(
            f"| {name} | {e['claims']} | {e['auroc_M57']:.3f} | {e['auroc_cover']:.3f} | {e['auroc_max']:.3f} "
            f"| {100 * e['bacc_M57']:.1f} | {100 * e['bacc_M57 or cover']:.1f} |"
        )
    lines += [
        "",
        "BAcc counts a claim as supported when M57 says so, or, in the combined rule, when the same verifier says "
        "so on the set-cover premise alone. The premise holds at most 4 sentences; the verifier truncates it to "
        "its own input limit.",
    ]
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description="Apply the stage 2 rule to AggreFact dev probe shards")
    parser.add_argument("--shards", nargs="+", required=True)
    parser.add_argument("--system", required=True)
    parser.add_argument("--audit", required=True, help="infoaudit JSON of the same shards")
    parser.add_argument("--swaps", required=True, help="cover_swaps JSON")
    parser.add_argument("--signal", choices=("cover", "gated"), default="cover")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    directories = [Path(d) for d in args.shards]
    heads = [json.loads(p.read_text(encoding="utf-8")) for d in directories for p in sorted(d.glob("*.json"))]
    if {h["split"] for h in heads} != {"dev"}:
        raise SystemExit("the rule is measured on dev only")
    audit = json.loads(Path(args.audit).read_text(encoding="utf-8"))
    swaps = json.loads(Path(args.swaps).read_text(encoding="utf-8"))
    result = {
        "system": args.system,
        "runs": sorted({h["run"]["id"] for h in heads}),
        "harness": sorted({h["run"]["commit"] for h in heads}),
        **evaluate(rows_of(read(directories), args.system, args.signal)),
    }
    out = Path(args.out)
    if args.signal == "gated":
        records = read(directories)
        calls = [
            r["systems"][args.system]["signals"]["gated_calls"] > 0
            for by_index in records.values()
            for r in by_index.values()
            if not r["systems"][args.system].get("error")
        ]
        result["gated_share"] = float(np.mean(calls))
        result["decision"] = judge_gated(result, audit, swaps)
        text = gated_markdown(result, audit, swaps, out.with_suffix(".md").read_text(encoding="utf-8"))
    else:
        result["decision"] = judge(result, audit, swaps)
        text = markdown(result, audit, swaps)
    out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    out.with_suffix(".md").write_text(text, encoding="utf-8", newline="\n")
    print(text)


if __name__ == "__main__":
    main()

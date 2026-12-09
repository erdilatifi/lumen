import argparse
import json
import sys
from collections import Counter
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

from ablation import read

RETRIEVAL_FALL = -0.05
ORACLE_GAIN = 0.01


def rows_of(directories: list[Path], system: str) -> list[dict[str, Any]]:
    out = []
    for subset, by_index in sorted(read(directories).items()):
        for index, record in sorted(by_index.items()):
            entry = record["systems"].get(system)
            if not entry or entry.get("error") or entry.get("score") is None:
                continue
            sentences = entry.get("sentences") or []
            out.append(
                {
                    "subset": subset,
                    "index": int(index),
                    "label": int(record["label"]),
                    "pred": int(entry["pred"]),
                    "doc": int(record["doc_chars"]),
                    "words": int(record["claim_words"]),
                    "n": len(sentences),
                    "reasons": {r for s in sentences for r in s.get("reasons", [])},
                    "best": [max(s["evidence_scores"], default=0.0) for s in sentences],
                }
            )
    return out


def recall(rows: list[dict[str, Any]], label: int) -> float:
    picked = [r["pred"] if label == 1 else 1 - r["pred"] for r in rows if r["label"] == label]
    return float(np.mean(picked)) if picked else float("nan")


def bacc(rows: list[dict[str, Any]]) -> float:
    return (recall(rows, 1) + recall(rows, 0)) / 2


def terciles(rows: list[dict[str, Any]], key: str) -> list[list[dict[str, Any]]]:
    values = np.array([r[key] for r in rows])
    cuts = np.quantile(values, [1 / 3, 2 / 3])
    bins = np.digitize(values, cuts)
    return [[r for r, b in zip(rows, bins, strict=True) if b == t] for t in range(3)]


def profile(rows: list[dict[str, Any]]) -> dict[str, Any]:
    subsets = sorted({r["subset"] for r in rows})
    by_subset: dict[str, Any] = {}
    falls, oracle = [], []
    for name in subsets:
        here = [r for r in rows if r["subset"] == name]
        small, mid, large = terciles(here, "doc")
        multi = [r for r in here if r["n"] > 1]
        single = [r for r in here if r["n"] == 1]
        gain = 0.0
        if multi and single:
            gap = recall(single, 1) - recall(multi, 1) if multi and any(r["label"] == 1 for r in multi) else 0.0
            share = sum(r["label"] == 1 for r in multi) / max(sum(r["label"] == 1 for r in here), 1)
            gain = max(gap, 0.0) * share / 2
        falls.append(recall(large, 1) - recall(small, 1))
        oracle.append(gain)
        by_subset[name] = {
            "claims": len(here),
            "supported_share": float(np.mean([r["label"] for r in here])),
            "false_rejects": sum(r["label"] == 1 and r["pred"] == 0 for r in here),
            "false_accepts": sum(r["label"] == 0 and r["pred"] == 1 for r in here),
            "multi_sentence": len(multi),
            "recall_supported_short_mid_long_doc": [recall(t, 1) for t in (small, mid, large)],
            "recall_unsupported_short_mid_long_doc": [recall(t, 0) for t in (small, mid, large)],
            "bacc": bacc(here),
            "oracle_multi_sentence_gain": gain,
        }
    rejects = [r for r in rows if r["label"] == 1 and r["pred"] == 0]
    accepts = [r for r in rows if r["label"] == 0 and r["pred"] == 1]
    on_supported = Counter(x for r in rows if r["label"] == 1 for x in r["reasons"])
    on_unsupported = Counter(x for r in rows if r["label"] == 0 for x in r["reasons"])
    guards = sorted(k for k in set(on_supported) | set(on_unsupported) if k.endswith("_mismatch"))
    single_rejects = [r for r in rejects if r["n"] == 1]
    best = np.array([r["best"][0] for r in single_rejects])
    return {
        "claims": len(rows),
        "false_rejects": len(rejects),
        "false_accepts": len(accepts),
        "multi_sentence_claims": sum(r["n"] > 1 for r in rows),
        "multi_sentence_false_rejects": sum(r["n"] > 1 for r in rejects),
        "retrieval_fall_mean": float(np.mean(falls)),
        "retrieval_mechanism": bool(np.mean(falls) <= RETRIEVAL_FALL),
        "oracle_multi_sentence_gain": float(np.mean(oracle)),
        "splitting_decomposition_qualifies": bool(np.mean(oracle) >= ORACLE_GAIN),
        "reasons_on_false_rejects": dict(Counter(x for r in rejects for x in r["reasons"]).most_common()),
        "guards": {
            g: {"on_supported": on_supported[g], "on_unsupported": on_unsupported[g]} for g in guards
        },
        "single_sentence_false_reject_best_evidence_quantiles": {
            str(q): float(v) for q, v in zip((0.1, 0.25, 0.5, 0.75, 0.9), np.quantile(best, [0.1, 0.25, 0.5, 0.75, 0.9]), strict=True)
        },
        "single_sentence_false_rejects_with_evidence_at_least_half": float((best >= 0.5).mean()),
        "subsets": by_subset,
    }


def markdown(result: dict[str, Any], system: str) -> str:
    lines = [
        "# Remaining-error profile on LLM-AggreFact dev",
        "",
        f"System `{system}`, {result['claims']} claims. No test read. Rule: `docs/prereg/2026-12-09-error-profile.md`.",
        "",
        "## Verdict",
        "",
        (
            f"- Retrieval: supported recall changes by {100 * result['retrieval_fall_mean']:+.1f} points from the shortest to the longest "
            f"document tercile, mean over subsets (mechanism needs at most {100 * RETRIEVAL_FALL:.0f}): "
            f"{'a mechanism' if result['retrieval_mechanism'] else 'no mechanism'}."
        ),
        (
            f"- Splitting and decomposition: {result['multi_sentence_claims']} of {result['claims']} claims "
            f"({100 * result['multi_sentence_claims'] / result['claims']:.1f}%) and {result['multi_sentence_false_rejects']} of "
            f"{result['false_rejects']} false rejections have more than one sentence; the oracle bound is "
            f"{100 * result['oracle_multi_sentence_gain']:+.2f} points of balanced accuracy (needs +{100 * ORACLE_GAIN:.1f}): "
            f"{'qualifies' if result['splitting_decomposition_qualifies'] else 'does not qualify'}."
        ),
        (
            f"- A try is justified for: "
            f"{', '.join(k for k, v in (('retrieval', result['retrieval_mechanism']), ('splitting and decomposition', result['splitting_decomposition_qualifies'])) if v) or 'none'}."
        ),
        "",
        f"False rejections {result['false_rejects']}, false accepts {result['false_accepts']}. "
        f"Single-sentence false rejections: best evidence score quantiles (10, 25, 50, 75, 90%) "
        f"{', '.join(f'{v:.3f}' for v in result['single_sentence_false_reject_best_evidence_quantiles'].values())}; "
        f"{100 * result['single_sentence_false_rejects_with_evidence_at_least_half']:.1f}% have a read with entailment at least 0.5.",
        "",
        "## Reasons on false rejections",
        "",
        ", ".join(f"`{k}` {v}" for k, v in result["reasons_on_false_rejects"].items()) + ".",
        "",
        "## Typed guards by label (claims carrying the reason)",
        "",
        "| reason | on supported claims | on unsupported claims |",
        "| --- | ---: | ---: |",
    ]
    for name, e in result["guards"].items():
        lines.append(f"| `{name}` | {e['on_supported']} | {e['on_unsupported']} |")
    lines += [
        "",
        "## By subset",
        "",
        "| subset | claims | supported share | false rejects | false accepts | multi-sentence | recall supported short / mid / long doc | BAcc |",
        "| --- | ---: | ---: | ---: | ---: | ---: | --- | ---: |",
    ]
    for name, e in result["subsets"].items():
        r = e["recall_supported_short_mid_long_doc"]
        lines.append(
            f"| {name} | {e['claims']} | {100 * e['supported_share']:.0f}% | {e['false_rejects']} | {e['false_accepts']} "
            f"| {e['multi_sentence']} | {' / '.join(f'{100 * v:.0f}' for v in r)} | {100 * e['bacc']:.1f} |"
        )
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description="Profile the remaining errors on dev shards")
    parser.add_argument("--shards", nargs="+", required=True)
    parser.add_argument("--system", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    rows = rows_of([Path(d) for d in args.shards], args.system)
    result = profile(rows)
    out = Path(args.out)
    out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    text = markdown(result, args.system)
    out.with_suffix(".md").write_text(text, encoding="utf-8", newline="\n")
    print(text)


if __name__ == "__main__":
    main()

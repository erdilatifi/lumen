import argparse
import json
import sys
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

from ablation import read

GAIN = 0.005
LOSS = 0.02


def bacc(labels: np.ndarray, preds: np.ndarray) -> float:
    return float((preds[labels == 1].mean() + 1 - preds[labels == 0].mean()) / 2)


def main() -> None:
    parser = argparse.ArgumentParser(description="The one splitting try of 2026-12-09-error-profile.md")
    parser.add_argument("--shards", nargs="+", required=True)
    parser.add_argument("--system", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    subsets = read([Path(d) for d in args.shards])
    result: dict[str, dict[str, Any]] = {}
    for name, by_index in sorted(subsets.items()):
        labels, was, now = [], [], []
        for record in by_index.values():
            entry = record["systems"].get(args.system)
            if not entry or entry.get("error") or entry.get("score") is None:
                continue
            multi = len(entry["sentences"] or []) > 1
            labels.append(int(record["label"]))
            was.append(int(entry["pred"]))
            now.append(int(entry["pred"] or (multi and entry["signals"]["cover_supported"] >= 0.5)))
        y, b, a = np.array(labels), np.array(was), np.array(now)
        result[name] = {
            "claims": len(y),
            "bacc_before": bacc(y, b),
            "bacc_after": bacc(y, a),
            "changed": int((a != b).sum()),
        }
    before = float(np.mean([e["bacc_before"] for e in result.values()]))
    after = float(np.mean([e["bacc_after"] for e in result.values()]))
    worst = min(e["bacc_after"] - e["bacc_before"] for e in result.values())
    keep = bool(after - before >= GAIN and worst >= -LOSS)
    summary = {
        "system": args.system,
        "bacc_before": before,
        "bacc_after": after,
        "gain": after - before,
        "worst_subset": worst,
        "keep": keep,
        "subsets": result,
    }
    out = Path(args.out)
    out.with_suffix(".json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8", newline="\n")
    lines = [
        "# Splitting try on LLM-AggreFact dev",
        "",
        f"System `{args.system}`. Rule: `docs/prereg/2026-12-09-error-profile.md` (the one try). No test read, no new run.",
        "",
        "## Verdict",
        "",
        f"{'Keep: build it.' if keep else 'Not kept: the fix is not built.'} Average BAcc {100 * before:.2f} before, {100 * after:.2f} after; gain {100 * (after - before):+.2f} (needed +{100 * GAIN:.1f}); worst subset {100 * worst:+.2f} (allowed -2).",
        "",
        "| subset | claims | claims changed | BAcc before | BAcc after |",
        "| --- | ---: | ---: | ---: | ---: |",
    ]
    lines += [
        f"| {n} | {e['claims']} | {e['changed']} | {100 * e['bacc_before']:.2f} | {100 * e['bacc_after']:.2f} |"
        for n, e in result.items()
    ]
    text = "\n".join(lines) + "\n"
    out.with_suffix(".md").write_text(text, encoding="utf-8", newline="\n")
    print(text)


if __name__ == "__main__":
    main()

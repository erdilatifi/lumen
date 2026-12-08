import argparse
import json
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import run

ROOT = Path(__file__).resolve().parents[2]
CLAIMS = ROOT / "benchmarks" / "labels" / "claims-swaps.jsonl"
REQUIRED = 101


def measure(probe: run.Probe, rows: list[dict], signal: str = "cover") -> dict:
    probe.prepare([row["premise"]["text"] for row in rows])
    out = []
    if signal == "atom":
        for row in rows:
            verdict = probe.check(row["premise"]["text"], row["claim"])
            out.append(
                {
                    "id": row["id"],
                    "label": row["label"],
                    "pred": verdict.pred,
                    "score": verdict.score,
                    "atoms": verdict.atoms,
                }
            )
        return {"claims": len(out), "rows": out}
    for row in rows:
        verdict = probe.check(row["premise"]["text"], row["claim"])
        signals = verdict.signals or {}
        out.append(
            {
                "id": row["id"],
                "construction": row["construction"],
                "label": row["label"],
                "m57": verdict.pred,
                "cover": int(signals[f"{signal}_supported"]),
                "score": verdict.score,
                "cover_score": signals[f"{signal}_score"],
            }
        )

    def agreed(rule: str) -> int:
        return sum((r["label"] == "supported") == bool(r["m57"] or (rule == "either" and r["cover"])) for r in out)

    return {
        "claims": len(out),
        "required": REQUIRED,
        "m57_agreement": agreed("m57"),
        "combined_agreement": agreed("either"),
        "rows": out,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Run the swaps claims through M57 and the set-cover rule")
    parser.add_argument("--system", required=True)
    parser.add_argument("--signal", choices=("cover", "gated", "atom"), default="cover")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    rows = [json.loads(line) for line in CLAIMS.read_text(encoding="utf-8").splitlines() if line]
    probe = run.Probe(args.system, {f"{args.signal}_score": run.SIGNALS[f"{args.signal}_score"]})
    result = {
        "run": os.environ.get("GITHUB_RUN_ID", "local"),
        "commit": os.environ.get("GITHUB_SHA", "local"),
        "system": args.system,
        **measure(probe, rows, args.signal),
    }
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    print({k: v for k, v in result.items() if k != "rows"})


if __name__ == "__main__":
    main()

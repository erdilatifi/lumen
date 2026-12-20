import argparse
import json
import os
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
FLOORS = (("swaps", 101), ("human-adjudicated", 94))
KAPPA = 0.60


def kappa(said: list[bool], truth: list[bool]) -> float:
    n = len(said)
    observed = sum(a == b for a, b in zip(said, truth, strict=True)) / n
    a, b = sum(said) / n, sum(truth) / n
    chance = a * b + (1 - a) * (1 - b)
    return (observed - chance) / (1 - chance) if chance < 1 else 0.0


def main() -> None:
    parser = argparse.ArgumentParser(description="Swap and human-label floors of one backend at its dev-A cut")
    parser.add_argument("name")
    parser.add_argument("--cut", type=float, required=True)
    parser.add_argument("--lumen", type=Path, required=True)
    parser.add_argument("--models", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    record_path = args.models / "backends" / args.name / "backend.json"
    record = json.loads(record_path.read_text(encoding="utf-8"))
    record["thresholds"] = {"supported": args.cut, "partial": min(record["thresholds"]["partial"], args.cut)}
    record_path.write_text(json.dumps(record, indent=2), encoding="utf-8")
    args.out.mkdir(parents=True, exist_ok=True)
    result = {"name": args.name, "cut": args.cut}
    for name, floor in FLOORS:
        claims = ROOT / "benchmarks" / "labels" / f"claims-{name}.jsonl"
        scores = args.out / f"floor-{name}-{args.name}.jsonl"
        subprocess.run(
            [str(args.lumen), "lab", "verify-bench", str(claims), "--verifiers", args.name, "--out", str(scores)],
            env={**os.environ, "LUMEN_MODELS_DIR": str(args.models)},
            check=True,
            stdout=subprocess.DEVNULL,
        )
        labels = {r["id"]: r["label"] for r in map(json.loads, claims.read_text(encoding="utf-8").splitlines())}
        rows = [json.loads(x) for x in scores.read_text(encoding="utf-8").splitlines()]
        rows = [r for r in rows if r["verifier"] == args.name]
        said = [r["verdict"] == "supported" for r in rows]
        truth = [labels[r["id"]] == "supported" for r in rows]
        right = sum(a == b for a, b in zip(said, truth, strict=True))
        agreement = round(kappa(said, truth), 2)
        passed = right >= floor and (name != "human-adjudicated" or agreement >= KAPPA)
        result[name] = {"right": right, "of": len(rows), "floor": floor, "kappa": agreement, "pass": passed}
    print(json.dumps(result))


if __name__ == "__main__":
    main()

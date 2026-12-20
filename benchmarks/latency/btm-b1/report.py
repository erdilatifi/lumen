import argparse
import collections
import json
import re
import statistics
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "aggrefact"))

from ablation import percentile

CONTROL = "nli-deberta-v3-xsmall (shipped)"
FAST = {"p50": 0.20, "p95": 1.70}
ACCURATE = {"p50": 0.73, "p95": 6.78}
ORDER = [
    CONTROL,
    "nli-deberta-v3-xsmall",
    "rand-deberta-v3-xsmall",
    "rand-deberta-v3-small",
    "rand-modernbert-base",
    "rand-deberta-v3-base",
    "rand-modernbert-large",
    "rand-deberta-v3-large",
]


def cpu_name(hardware: str) -> str:
    return re.split(r", \d+ logical CPUs", hardware)[0].split(", ")[-1]


def collect(shards: Path) -> dict[tuple[str, str], list[dict]]:
    out: dict[tuple[str, str], list[dict]] = collections.defaultdict(list)
    for path in sorted(shards.rglob("*.json")):
        shard = json.loads(path.read_text(encoding="utf-8"))
        directory = path.parent.name
        if directory.startswith("control-default-"):
            key = (CONTROL, "default")
        else:
            model, _, threads = directory.rpartition("-t")
            key = (model, threads)
        out[key].append(shard)
    return out


def measure(shards: list[dict]) -> dict:
    per_subset: dict[str, list[float]] = collections.defaultdict(list)
    for shard in shards:
        for record in shard["records"]:
            entry = record["systems"]["lumen"]
            assert entry["error"] is None, (shard["subset"], record["i"], entry["error"])
            per_subset[shard["subset"]].append(entry["ms"])
    groups = list(per_subset.values())
    replicas = len(shards) // len(per_subset)
    pooled = [ms for group in groups for ms in group]

    def macro(q: float) -> float:
        return statistics.fmean(percentile(g, q) for g in groups) / 1000

    return {
        "claims": len(pooled) // replicas,
        "replicas": replicas,
        "subsets": len(groups),
        "p50_s": round(percentile(pooled, 0.5) / 1000, 3),
        "p95_s": round(percentile(pooled, 0.95) / 1000, 3),
        "mean_s": round(statistics.fmean(pooled) / 1000, 3),
        "subset_mean_p50_s": round(macro(0.5), 3),
        "subset_mean_p95_s": round(macro(0.95), 3),
        "peak_rss_mb": max(s["run"]["checker_peak_rss_mb"] for s in shards),
        "cpus": dict(collections.Counter(cpu_name(s["run"]["hardware"]) for s in shards)),
    }


def meets(row: dict, bound: dict, prefix: str = "") -> bool:
    return row[f"{prefix}p50_s"] <= bound["p50"] and row[f"{prefix}p95_s"] <= bound["p95"]


def same_machine_ratios(shards: Path) -> dict[tuple[str, str], float]:
    jobs: dict[str, dict[str, float]] = collections.defaultdict(dict)
    for path in sorted(shards.rglob("*.json")):
        shard = json.loads(path.read_text(encoding="utf-8"))
        total = sum(r["systems"]["lumen"]["ms"] for r in shard["records"])
        jobs[path.relative_to(shards).parts[0]][path.parent.name] = total
    ratios: dict[tuple[str, str], list[float]] = collections.defaultdict(list)
    for directories in jobs.values():
        control = next(v for k, v in directories.items() if k.startswith("control-default-"))
        for directory, total in directories.items():
            if not directory.startswith("control-default-"):
                model, _, threads = directory.rpartition("-t")
                ratios[(model, threads)].append(total / control)
    return {key: round(statistics.median(values), 2) for key, values in ratios.items()}


def main() -> None:
    parser = argparse.ArgumentParser(description="Summarise the B1 timing shards")
    parser.add_argument("--shards", required=True, type=Path, help="one directory per artifact")
    parser.add_argument("--exports", required=True, type=Path)
    parser.add_argument("--run", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    found = collect(args.shards)
    ratios = same_machine_ratios(args.shards)
    rows = []
    for model in ORDER:
        for threads in ("default", "1", "2", "4"):
            if (model, threads) in found:
                row = {"model": model, "threads": threads, **measure(found[(model, threads)])}
                row["fast"] = meets(row, FAST)
                row["accurate"] = meets(row, ACCURATE)
                row["time_vs_shipped_same_runner"] = ratios.get((model, threads), 1.0)
                row["fast_subset_mean"] = meets(row, FAST, "subset_mean_")
                row["accurate_subset_mean"] = meets(row, ACCURATE, "subset_mean_")
                rows.append(row)
    exports = {}
    for path in sorted(args.exports.rglob("export.json")):
        meta = json.loads(path.read_text(encoding="utf-8"))
        exports[meta["name"]] = meta
    result = {
        "run": args.run,
        "commit": args.commit,
        "split": "dev",
        "max_per_subset": 100,
        "seed": 0,
        "bounds_s": {"fast": FAST, "accurate": ACCURATE},
        "rows": rows,
        "exports": exports,
    }
    args.out.with_suffix(".json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    print("| Model | Threads | p50 s | p95 s | Mean s | Subset-mean p50 / p95 s | Time vs shipped, same runner | Peak RSS MB | Fast | Accurate |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |")
    for r in rows:
        print(
            f"| {r['model']} | {r['threads']} | {r['p50_s']:.3f} | {r['p95_s']:.2f} | {r['mean_s']:.2f} | "
            f"{r['subset_mean_p50_s']:.2f} / {r['subset_mean_p95_s']:.2f} | {r['time_vs_shipped_same_runner']:.2f} | "
            f"{r['peak_rss_mb']} | {'yes' if r['fast'] else 'no'} | {'yes' if r['accurate'] else 'no'} |"
        )
    disagree = [r for r in rows if r["fast"] != r["fast_subset_mean"] or r["accurate"] != r["accurate_subset_mean"]]
    print("subset-mean percentiles change the outcome for:", [(r["model"], r["threads"]) for r in disagree])
    print("replicas:", {(r["model"], r["threads"]): r["replicas"] for r in rows})
    print("cpus:", dict(sum((collections.Counter(r["cpus"]) for r in rows), collections.Counter())))


if __name__ == "__main__":
    main()

import argparse
import json
import os
import platform
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BACKEND = "nli-deberta-v3-xsmall"
QUESTION = "What does the documentation say about this?"
CLAIM_SETS = {
    "human-adjudicated": "benchmarks/labels/claims-human-adjudicated.jsonl",
    "swaps": "benchmarks/labels/claims-swaps.jsonl",
    "construction": "benchmarks/labels/claims-construction.jsonl",
}
FLOORS = {"swaps": 101, "human-adjudicated": 94}
REQUEST_SETS = {
    "short": ("single.jsonl", None),
    "long": ("five.jsonl", None),
    "long-question": ("five.jsonl", QUESTION),
}
SUMMARY = re.compile(
    r"(\d+) requests, (\d+) sentences, ([\d.]+) s, [\d.]+ sentences/s, p50 ([\d.]+) ms, p95 ([\d.]+) ms"
)


def read(path: Path) -> list[dict]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line]


def write(path: Path, rows: list[dict]) -> None:
    path.write_text("".join(json.dumps(r, sort_keys=True) + "\n" for r in rows), encoding="utf-8", newline="\n")


def percentile(values: list[float], q: float) -> float:
    ranked = sorted(values)
    return ranked[max(0, min(len(ranked), -int(-q * len(ranked) // 1)) - 1)]


def cpu() -> str:
    try:
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return f"{line.split(':', 1)[1].strip()}, {os.cpu_count()} logical cores"
    except OSError:
        pass
    return f"{platform.processor()}, {os.cpu_count()} logical cores"


def bench_claims(lumen: str, out: Path, name: str, path: str, limit: int) -> tuple[list[dict], dict]:
    source = ROOT / path
    if limit:
        source = out / f"{name}.input.jsonl"
        write(source, read(ROOT / path)[:limit])
    scored = out / f"{name}.scored.jsonl"
    subprocess.run(
        [lumen, "lab", "verify-bench", str(source), "--verifiers", BACKEND, "--out", str(scored)], check=True
    )
    rows = [r for r in read(scored) if r["verifier"] == BACKEND]
    millis = [r["ms"] for r in rows]
    verdicts = [
        {
            "set": name,
            "id": r["id"],
            "verdict": "contradicted" if r.get("status") == "contradicted" else r["verdict"],
            "score": round(r["score"], 4),
        }
        for r in rows
    ]
    speed = {
        "set": name,
        "path": "server (lab verify-bench)",
        "sentences": len(rows),
        "seconds": round(sum(millis) / 1000, 3),
        "p50_ms": round(percentile(millis, 0.5), 1),
        "p95_ms": round(percentile(millis, 0.95), 1),
    }
    return verdicts, speed


def bench_requests(
    lumen: str, out: Path, name: str, source: str, question: str | None, limit: int
) -> tuple[list[dict], dict]:
    requests = read(ROOT / "benchmarks" / "verify-baseline" / source)
    if limit:
        requests = requests[:limit]
    if question:
        requests = [{**r, "question": question} for r in requests]
    path = out / f"{name}.input.jsonl"
    reports = out / f"{name}.reports.jsonl"
    write(path, requests)
    done = subprocess.run(
        [lumen, "verify", str(path), "--out", str(reports)], capture_output=True, text=True, encoding="utf-8"
    )
    found = SUMMARY.search(done.stderr)
    if done.returncode != 0 or not found:
        sys.exit(f"{name}: lumen verify exited {done.returncode}\n{done.stderr}")
    _, sentences, seconds, p50, p95 = found.groups()
    verdicts = [
        {
            "set": name,
            "id": f"{index}.{position}",
            "verdict": sentence["verdict"],
            "score": round(sentence["score"], 4),
        }
        for index, report in enumerate(read(reports))
        for position, sentence in enumerate(report["sentences"])
    ]
    speed = {
        "set": name,
        "path": "batch (lumen verify)",
        "sentences": int(sentences),
        "seconds": float(seconds),
        "p50_ms": float(p50),
        "p95_ms": float(p95),
    }
    return verdicts, speed


def run(args: argparse.Namespace) -> None:
    out = Path(args.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    lumen = str(Path(args.lumen).resolve())
    verdicts: list[dict] = []
    speeds: list[dict] = []
    results = [bench_claims(lumen, out, name, path, args.limit) for name, path in CLAIM_SETS.items()]
    results += [bench_requests(lumen, out, name, *spec, args.limit) for name, spec in REQUEST_SETS.items()]
    for rows, speed in results:
        verdicts += rows
        speeds.append(speed)
    write(out / "verdicts.jsonl", verdicts)
    meta = {"backend": BACKEND, "commit": args.commit, "cpu": cpu(), "os": platform.platform(), "speed": speeds}
    (out / "speed.json").write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8", newline="\n")
    for s in speeds:
        print(f"{s['set']}: {s['sentences'] / s['seconds']:.2f} sentences/s, p50 {s['p50_ms']} ms, p95 {s['p95_ms']} ms")


def keyed(path: Path) -> dict[tuple[str, str], dict]:
    return {(r["set"], r["id"]): r for r in read(path)}


def differences(
    before: dict[tuple[str, str], dict], after: dict[tuple[str, str], dict]
) -> tuple[list[tuple[str, str]], list[float]]:
    if before.keys() != after.keys():
        sys.exit(f"the two runs hold different sentences: {len(before)} and {len(after)}")
    flips = [k for k in before if before[k]["verdict"] != after[k]["verdict"]]
    return flips, [abs(before[k]["score"] - after[k]["score"]) for k in before]


def agreement(rows: dict[tuple[str, str], dict], name: str, path: str) -> str:
    labels = {r["id"]: r["label"] for r in read(ROOT / path)}
    held = [(labels[k[1]], r["verdict"]) for k, r in rows.items() if k[0] == name]
    right = sum((label == "supported") == (verdict == "supported") for label, verdict in held)
    return f"{right} of {len(held)}"


def agreed(rows: dict[tuple[str, str], dict], name: str) -> int:
    labels = {r["id"]: r["label"] for r in read(ROOT / CLAIM_SETS[name])}
    held = {k[1]: r["verdict"] for k, r in rows.items() if k[0] == name}
    if held.keys() != labels.keys():
        sys.exit(f"{name}: {len(held)} verdicts for {len(labels)} labelled claims; a floor needs one per whole claim")
    return sum((labels[i] == "supported") == (verdict == "supported") for i, verdict in held.items())


def floors(args: argparse.Namespace) -> None:
    rows = keyed(Path(args.verdicts))
    short = []
    for name, floor in FLOORS.items():
        right = agreed(rows, name)
        print(f"{name}: {right} agree, floor {floor}")
        if right < floor:
            short.append(name)
    if short:
        sys.exit(f"below the floor: {', '.join(short)}")


def goldens() -> list[Path]:
    return sorted(Path(__file__).parent.glob("golden-*.jsonl"))


def check(args: argparse.Namespace) -> None:
    got = keyed(Path(args.verdicts))
    results = []
    for path in goldens():
        golden = keyed(path)
        flips, gaps = differences(golden, got)
        largest = max(gaps)
        print(f"{len(golden)} sentences against {path.name}, {len(flips)} verdict changes, largest gap {largest:.4f}")
        results.append((len(flips), largest, path, golden, flips))
    count, largest, path, golden, flips = min(results, key=lambda r: (r[0], r[1]))
    for k in flips:
        print(f"{k}: {golden[k]['verdict']} -> {got[k]['verdict']} ({golden[k]['score']} -> {got[k]['score']})")
    if count or largest > args.epsilon:
        sys.exit(f"verdicts differ from every reference; closest is {path.name} (epsilon {args.epsilon})")
    print(f"matches {path.name}")


def report(args: argparse.Namespace) -> None:
    base, head = Path(args.base), Path(args.head)
    meta = {side: json.loads((p / "speed.json").read_text(encoding="utf-8")) for side, p in (("base", base), ("head", head))}
    before, after = keyed(base / "verdicts.jsonl"), keyed(head / "verdicts.jsonl")
    flips, gaps = differences(before, after)
    lines = [
        "# verify-speed",
        "",
        "Label type: measured. One run per binary, same runner, base then head.",
        "",
        f"- Backend: `{meta['head']['backend']}` (INT8 ONNX, CPU).",
        f"- Base commit: `{meta['base']['commit']}`. Head commit: `{meta['head']['commit']}`.",
        f"- Hardware: {meta['head']['cpu']}; {meta['head']['os']}.",
        "- Release builds. Times exclude model loading.",
        "",
        "| Set | Path | n sentences | Base sentences/s | Head sentences/s | Base p50 / p95 ms | Head p50 / p95 ms |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: |",
    ]
    for b, h in zip(meta["base"]["speed"], meta["head"]["speed"], strict=True):
        lines.append(
            f"| {h['set']} | {h['path']} | {h['sentences']} | {b['sentences'] / b['seconds']:.2f} "
            f"| {h['sentences'] / h['seconds']:.2f} | {b['p50_ms']} / {b['p95_ms']} | {h['p50_ms']} / {h['p95_ms']} |"
        )
    lines += [
        "",
        "p50 and p95 are per claim on the server path and per request on the batch path "
        "(`short`: one claim per request; `long`: five claims and five passages).",
        "",
        "## Verdicts, base against head",
        "",
        f"{len(flips)} of {len(before)} sentences change verdict. Largest score difference {max(gaps):.4f}; "
        f"{sum(g > 0.02 for g in gaps)} sentences differ by more than 0.02.",
        "",
        "| Labelled set | Supported-or-not agreement, base | head |",
        "| --- | ---: | ---: |",
    ]
    lines += [
        f"| {name} | {agreement(before, name, path)} | {agreement(after, name, path)} |"
        for name, path in CLAIM_SETS.items()
    ]
    if flips:
        lines += ["", "| Set | Id | Base | Head |", "| --- | --- | --- | --- |"]
        lines += [
            f"| {k[0]} | {k[1]} | {before[k]['verdict']} {before[k]['score']} | {after[k]['verdict']} {after[k]['score']} |"
            for k in flips
        ]
    Path(args.out).write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print("\n".join(lines))


def main() -> None:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(required=True)
    p = commands.add_parser("run")
    p.add_argument("--lumen", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--commit", required=True)
    p.add_argument("--limit", type=int, default=0)
    p.set_defaults(go=run)
    p = commands.add_parser("check")
    p.add_argument("--verdicts", required=True)
    p.add_argument("--epsilon", type=float, default=0.02)
    p.set_defaults(go=check)
    p = commands.add_parser("floors")
    p.add_argument("--verdicts", required=True)
    p.set_defaults(go=floors)
    p = commands.add_parser("report")
    p.add_argument("--base", required=True)
    p.add_argument("--head", required=True)
    p.add_argument("--out", required=True)
    p.set_defaults(go=report)
    args = parser.parse_args()
    args.go(args)


if __name__ == "__main__":
    main()

import argparse
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

import combine
import keep
import numpy as np
from ablation import predict, read
from absence_eval import bacc

GRID = (0.45, 0.35, 0.25, 0.15, 0.1, 0.05)
BUILT = 0.45
COMBINER_GAIN = 0.005
SUBSET_LOSS = 0.02


def margin_grid(
    rows: list[dict[str, Any]], system: str, risks: dict[float, Path], backend: str | None = None
) -> dict[str, Any]:
    labels = np.array([r["label"] for r in rows])
    groups = np.array([r["subset"] for r in rows])
    grid = {}
    for margin in GRID:
        preds = np.array([predict(r["systems"][system], margin, 1.0) for r in rows], float)
        grid[margin] = {
            "bacc": bacc(labels, preds, groups),
            "risk": keep.risk(risks[margin], margin, backend) if margin in risks else None,
        }
    allowed = [m for m in GRID if grid[m]["risk"] is not None and grid[m]["risk"] <= keep.RISK_CAP]
    chosen = max(allowed, key=lambda m: (grid[m]["bacc"], m)) if allowed else None
    missing = [
        m for m in GRID if grid[m]["risk"] is None and (chosen is None or grid[m]["bacc"] > grid[chosen]["bacc"])
    ]
    return {
        "grid": {str(m): v for m, v in grid.items()},
        "chosen": None if missing else chosen,
        "needs_risk": missing,
    }


def margin_lines(system: str, result: dict[str, Any]) -> list[str]:
    if result["needs_risk"]:
        verdict = f"Incomplete: measure the RAGTruth fit risk at margins {result['needs_risk']}."
    elif result["chosen"] is None:
        verdict = "No margin keeps the RAGTruth fit risk at or below 0.05."
    else:
        verdict = f"Margin **{result['chosen']}**."
    lines = [f"# P-B7: margin grid, `{system}`", "", verdict, "", "| margin | dev BAcc | RAGTruth fit risk |"]
    lines.append("| ---: | ---: | ---: |")
    for margin, e in result["grid"].items():
        found = "not measured" if e["risk"] is None else f"{e['risk']:.3f}"
        lines.append(f"| {margin} | {keep.points(e['bacc'])} | {found} |")
    return lines


def localised(subsets: dict[str, dict[int, dict[str, Any]]], system: str, margin: float) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for subset, by_index in subsets.items():
        out[subset] = {
            index: {**record, "systems": {system: local_entry(record["systems"][system], margin)}}
            for index, record in by_index.items()
            if system in record["systems"] and not record["systems"][system].get("error")
        }
    return out


def local_entry(entry: dict[str, Any], margin: float) -> dict[str, Any]:
    signals = entry.get("signals") or {}
    if "local_novel_mass" not in signals:
        raise SystemExit(
            "the shards carry no request-local novel_mass: score them with this harness's probe or --signals"
        )
    return {
        **entry,
        "pred": predict(entry, margin, 1.0),
        "signals": {**signals, "novel_mass": signals["local_novel_mass"]},
    }


def decider(model: dict[str, Any], margin: float, override: bool) -> keep.Decide:
    def decide(entry: dict[str, Any]) -> int:
        values = combine.inputs(local_entry(entry, margin))
        rows = {k: np.array([v]) for k, v in values.items()}
        raw, _ = combine.apply(model, rows, np.ones(1, dtype=bool))
        if not override:
            return int(raw[0] >= model["cut"])
        pred = predict(entry, margin, 1.0)
        return int(raw[0] >= model["t_high"] or (pred == 1 and raw[0] >= model["t_low"]))

    return decide


def refit(
    subsets: dict[str, dict[int, dict[str, Any]]],
    system: str,
    margin: float,
    floors: Path | None = None,
    risk: Path | None = None,
    override: bool = True,
) -> dict[str, Any]:
    rows = combine.rows_of(localised(subsets, system, margin), system)
    measured = combine.evaluate(rows, override)
    everything = np.ones(len(rows["label"]), dtype=bool)
    model = combine.fit(rows, everything)
    if override:
        raw, _ = combine.apply(model, rows, everything)
        model["t_low"], model["t_high"] = combine.two_cuts(raw, rows["label"], rows["pred"], rows["subset"])
    found = keep.floors(floors, decider(model, margin, override), risk)
    gain_holds = measured["bacc_gain"] >= COMBINER_GAIN - 1e-12
    worst_holds = measured["worst_subset_bacc_change"] >= -SUBSET_LOSS - 1e-12
    return {
        "system": system,
        "margin": margin,
        "override": override,
        "claims": measured["claims"],
        "bacc_product": measured["bacc_product"],
        "bacc_combined": measured["bacc_combined"],
        "bacc_gain": measured["bacc_gain"],
        "worst_subset_bacc_change": measured["worst_subset_bacc_change"],
        "subsets": measured["subsets"],
        "model": model,
        "floors": found,
        "port": bool(gain_holds and worst_holds and found["passes"]),
    }


def combiner_lines(result: dict[str, Any]) -> list[str]:
    verdict = (
        "The harness passes: port to Rust, then check that it reproduces at least 99% of dev-B verdicts."
        if result["port"]
        else "Stop: the combiner is not ported."
    )
    lines = [
        f"# P-B7: combiner refit, `{result['system']}`, margin {result['margin']}",
        "",
        verdict,
        "",
        f"- Leave one subset out over {result['claims']} dev claims: {keep.points(result['bacc_product'])} to "
        f"{keep.points(result['bacc_combined'])}, gain {keep.points(result['bacc_gain'])} (needs 0.50).",
        f"- Worst subset {keep.points(result['worst_subset_bacc_change'])} (allowed -2.00).",
        f"- {keep.floor_line(result['floors'])}",
        "",
        "| subset | claims | BAcc product | BAcc combined |",
        "| --- | ---: | ---: | ---: |",
    ]
    for name, e in result["subsets"].items():
        lines.append(
            f"| {name} | {e['claims']} | {keep.points(e['bacc_product'])} | {keep.points(e['bacc_combined'])} |"
        )
    return lines


def main() -> None:
    parser = argparse.ArgumentParser(description="B7: margin grid and combiner refit on dev")
    commands = parser.add_subparsers(dest="command", required=True)
    shared = argparse.ArgumentParser(add_help=False)
    shared.add_argument("--shards", nargs="+", required=True)
    shared.add_argument("--system", required=True)
    shared.add_argument("--out", required=True)
    grid = commands.add_parser("margin", parents=[shared])
    grid.add_argument("--built", type=float, required=True, help="the margin the shards were built at, 0.45")
    grid.add_argument("--risk", nargs="*", default=[], help="margin=RAGTruth fit report built at that margin")
    grid.add_argument("--backend-name")
    fitted = commands.add_parser("combine", parents=[shared])
    fitted.add_argument("--margin", type=float, required=True)
    fitted.add_argument("--floors")
    fitted.add_argument("--risk")
    fitted.add_argument("--no-override", action="store_true", help="the registered stage 5 design, not its variant")
    args = parser.parse_args()
    directories = [Path(d) for d in args.shards]
    keep.require_dev(directories)
    subsets = read(directories)
    if args.command == "margin":
        if args.built < max(GRID):
            raise SystemExit(f"replaying the grid needs shards built at margin {BUILT}")
        risks = {float(k): Path(v) for k, v in (item.split("=", 1) for item in args.risk)}
        result = margin_grid(keep.table(subsets, [args.system]), args.system, risks, args.backend_name)
        keep.write(Path(args.out), {"system": args.system, **result}, margin_lines(args.system, result))
        return
    result = refit(
        subsets,
        args.system,
        args.margin,
        Path(args.floors) if args.floors else None,
        Path(args.risk) if args.risk else None,
        not args.no_override,
    )
    keep.write(Path(args.out), result, combiner_lines(result))


if __name__ == "__main__":
    main()

import argparse
import json
import sys
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

import keep
import numpy as np
from ablation import predict, read, sentence_ok
from absence_eval import bacc

SHARE_CAP = 0.4
KEPT_FLOOR = 0.98
P50_MS = 200.0
P95_MS = 6780.0
RSS_CAP_MB = 2000
CUTS = 81
CASCADE = "cascade"


def escalated(score: float | None, low: float, high: float) -> bool:
    return score is None or low <= score < high


def settled(sentence: dict[str, Any], margin: float) -> dict[str, Any]:
    if sentence_ok(sentence, margin):
        return {**sentence, "verdict": "supported"}
    verdict = "uncertain" if sentence["verdict"] == "supported" else sentence["verdict"]
    return {**sentence, "verdict": verdict, "reasons": [r for r in sentence.get("reasons", []) if r != "low_margin"]}


def paired(fast: dict[str, Any], accurate: dict[str, Any]) -> list[tuple[dict[str, Any], dict[str, Any]]] | None:
    if fast.get("error") or accurate.get("error") or not fast.get("sentences") or not accurate.get("sentences"):
        return None
    if len(fast["sentences"]) != len(accurate["sentences"]):
        raise SystemExit("the tiers split a claim differently, so their sentences cannot be routed")
    return list(zip(fast["sentences"], accurate["sentences"], strict=True))


def merged(fast: dict[str, Any], accurate: dict[str, Any], margins: tuple[float, float], band: list[float]) -> dict:
    pairs = paired(fast, accurate)
    if pairs is None:
        asked = bool(fast.get("error")) or escalated(fast.get("score"), *band)
        chosen, margin = (accurate, margins[1]) if asked else (fast, margins[0])
        entry = {**chosen, "pred": predict(chosen, margin, 1.0)}
    else:
        routed = [escalated(f["score"], *band) for f, _ in pairs]
        asked = any(routed)
        sentences = [
            settled(a if large else f, margins[1] if large else margins[0])
            for (f, a), large in zip(pairs, routed, strict=True)
        ]
        entry = {
            **fast,
            "sentences": sentences,
            "score": min(s["score"] for s in sentences),
            "pred": int(all(s["verdict"] == "supported" for s in sentences)),
        }
    return {
        **entry,
        "ms": fast["ms"] + (accurate["ms"] if asked else 0.0),
        "error": entry.get("error"),
        "escalated": asked,
    }


def units(fast: dict[str, Any], accurate: dict[str, Any], margins: tuple[float, float]) -> list[tuple]:
    pairs = paired(fast, accurate)
    if pairs is None:
        score = np.nan if fast.get("error") or fast.get("score") is None else fast["score"]
        return [(score, predict(fast, margins[0], 1.0), predict(accurate, margins[1], 1.0))]
    return [(f["score"], sentence_ok(f, margins[0]), sentence_ok(a, margins[1])) for f, a in pairs]


def arrays(rows: list[dict[str, Any]], names: tuple[str, str], margins: tuple[float, float]) -> dict[str, np.ndarray]:
    fast, accurate = ([r["systems"][n] for r in rows] for n in names)
    found = [units(f, a, margins) for f, a in zip(fast, accurate, strict=True)]
    score, small, large = (np.array(column, float) for column in zip(*(u for claim in found for u in claim), strict=True))
    return {
        "label": np.array([r["label"] for r in rows]),
        "subset": np.array([r["subset"] for r in rows]),
        "start": np.cumsum([0, *(len(claim) for claim in found[:-1])]),
        "score": score,
        "fast_unit": small,
        "accurate_unit": large,
        "fast": np.array([predict(e, margins[0], 1.0) for e in fast], float),
        "accurate": np.array([predict(e, margins[1], 1.0) for e in accurate], float),
    }


def measure(values: dict[str, np.ndarray], low: float, high: float) -> dict[str, Any]:
    labels, groups, score, start = values["label"], values["subset"], values["score"], values["start"]
    asked = np.isnan(score) | ((score >= low) & (score < high))
    held = np.where(asked, values["accurate_unit"], values["fast_unit"])
    preds = np.minimum.reduceat(held, start)
    found = {name: bacc(labels, p, groups) for name, p in (("fast", values["fast"]), ("accurate", values["accurate"]))}
    found["cascade"] = bacc(labels, preds, groups)
    gain = found["accurate"] - found["fast"]
    return {
        "share": float(np.maximum.reduceat(asked.astype(float), start).mean()),
        **{f"bacc_{k}": v for k, v in found.items()},
        "kept": (found["cascade"] - found["fast"]) / gain if gain > 0 else None,
    }


def fit(values: dict[str, np.ndarray]) -> tuple[float, float]:
    scores = values["score"][~np.isnan(values["score"])]
    cuts = np.unique(np.round(np.concatenate([[0.0, 1.01], np.quantile(scores, np.linspace(0, 1, CUTS))]), 4))
    best, fallback = None, None
    for i, low in enumerate(cuts):
        for high in cuts[i:]:
            found = measure(values, low, high)
            if found["share"] > SHARE_CAP or found["kept"] is None:
                continue
            band = (float(low), float(high))
            if found["kept"] >= KEPT_FLOOR:
                rank = (found["share"], -found["bacc_cascade"], band)
                best = rank if best is None else min(best, rank)
            rank = (-found["bacc_cascade"], found["share"], band)
            fallback = rank if fallback is None else min(fallback, rank)
    chosen = best or fallback
    if chosen is None:
        raise SystemExit("the accurate tier gains nothing over the fast tier on dev-A, or no band fits the share cap")
    return chosen[2]


def floor_entries(
    paths: tuple[Path, Path], margins: tuple[float, float], band: list[float]
) -> dict[str, list[dict[str, Any]]]:
    fast, accurate = (json.loads(p.read_text(encoding="utf-8")) for p in paths)
    out = {}
    for name, rows in fast.items():
        other = {r["id"]: r for r in accurate[name]}
        out[name] = [
            {**r, "entry": merged({"ms": 0.0, **r["entry"]}, {"ms": 0.0, **other[r["id"]]["entry"]}, margins, band)}
            for r in rows
        ]
    return out


def evaluate(
    rows: list[dict[str, Any]],
    names: tuple[str, str],
    margins: tuple[float, float],
    floors: Path | None = None,
    risk: Path | None = None,
    peak_rss_mb: float | None = None,
) -> dict[str, Any]:
    held = keep.dev_b(rows)
    fitting = [r for r, b in zip(rows, held, strict=True) if not b]
    measured = [r for r, b in zip(rows, held, strict=True) if b]
    band = list(fit(arrays(fitting, names, margins)))
    on_a, on_b = (measure(arrays(part, names, margins), *band) for part in (fitting, measured))
    ms = [merged(r["systems"][names[0]], r["systems"][names[1]], margins, band)["ms"] for r in measured]
    latency = keep.latency(ms, "fast")
    latency = {"p50_ms": latency["p50_ms"], "p95_ms": latency["p95_ms"], "peak_rss_mb": peak_rss_mb}
    found = keep.floors(floors, lambda e: e["pred"], risk)
    checks = {
        "at most 40% escalate": on_b["share"] <= SHARE_CAP,
        "keeps at least 98% of the gain": on_b["kept"] is not None and on_b["kept"] >= KEPT_FLOOR - 1e-12,
        "p50 at most 0.20 s": latency["p50_ms"] <= P50_MS,
        "p95 at most 6.78 s": latency["p95_ms"] <= P95_MS,
        "peak RAM at most 2.0 GB": peak_rss_mb is not None and peak_rss_mb <= RSS_CAP_MB,
        "floors": found["passes"],
    }
    return {
        "fast": names[0],
        "accurate": names[1],
        "margins": list(margins),
        "band": band,
        "dev_a": on_a,
        "dev_b": on_b,
        "dev_b_claims": len(measured),
        "latency": latency,
        "floors": found,
        "checks": {k: bool(v) for k, v in checks.items()},
        "passes": bool(all(checks.values())),
    }


def markdown(result: dict[str, Any]) -> list[str]:
    low, high = result["band"]
    a, b, t = result["dev_a"], result["dev_b"], result["latency"]
    kept = "n/a" if b["kept"] is None else f"{100 * b['kept']:.1f}%"
    rss = "not measured" if t["peak_rss_mb"] is None else f"{t['peak_rss_mb']:.0f} MB"
    lines = [
        f"# P-B8: cascade from `{result['fast']}` to `{result['accurate']}`",
        "",
        f"{'Passes' if result['passes'] else 'Does not pass'}. Escalate {low:.4f} <= fast score < {high:.4f}, "
        "fitted on dev-A.",
        "",
        "| | escalated | fast BAcc | accurate BAcc | cascade BAcc |",
        "| --- | ---: | ---: | ---: | ---: |",
    ]
    for name, e in (("dev-A", a), ("dev-B", b)):
        values = [keep.points(e[f"bacc_{k}"]) for k in ("fast", "accurate", "cascade")]
        lines.append(f"| {name} | {100 * e['share']:.1f}% | " + " | ".join(values) + " |")
    lines += [
        "",
        f"- Share of the accurate tier's dev-B gain kept: {kept}.",
        f"- Latency, fast plus accurate where escalated: p50 {t['p50_ms']:.0f} ms, p95 {t['p95_ms']:.0f} ms. "
        f"Peak RAM: {rss}.",
        f"- {keep.floor_line(result['floors'])}",
        "",
        "| check | passed |",
        "| --- | --- |",
        *[f"| {name} | {'yes' if ok else 'no'} |" for name, ok in result["checks"].items()],
    ]
    return lines


def write_shards(directories: list[Path], out: Path, result: dict[str, Any]) -> None:
    subsets = read(directories)
    first = json.loads(sorted(directories[0].glob("*.json"))[0].read_text(encoding="utf-8"))
    out.mkdir(parents=True, exist_ok=True)
    margins = (result["margins"][0], result["margins"][1])
    for subset, by_index in subsets.items():
        records = [
            {
                **record,
                "systems": {
                    CASCADE: merged(
                        record["systems"][result["fast"]],
                        record["systems"][result["accurate"]],
                        margins,
                        result["band"],
                    )
                },
            }
            for _, record in sorted(by_index.items())
            if {result["fast"], result["accurate"]} <= record["systems"].keys()
        ]
        body = {**first, "subset": subset, "systems": {CASCADE: {"band": result["band"]}}, "records": records}
        (out / f"{subset}.cascade.json").write_text(json.dumps(body) + "\n", encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description="B8: fit the escalation band on dev-A, measure it on dev-B")
    parser.add_argument("--shards", nargs="+", required=True)
    parser.add_argument("--fast", required=True)
    parser.add_argument("--accurate", required=True)
    parser.add_argument("--fast-margin", type=float, required=True)
    parser.add_argument("--accurate-margin", type=float, required=True)
    parser.add_argument("--floors", nargs=2, metavar=("FAST", "ACCURATE"), help="floors json of each tier")
    parser.add_argument("--risk", help="RAGTruth fit report of the cascade")
    parser.add_argument("--peak-rss-mb", type=float, help="peak RAM of a run with both tiers loaded")
    parser.add_argument("--write-shards", help="write the cascade's per-claim shards here, for judge_tier.py")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    directories = [Path(d) for d in args.shards]
    keep.require_dev(directories)
    names, margins = (args.fast, args.accurate), (args.fast_margin, args.accurate_margin)
    rows = keep.table(read(directories), list(names))
    floors = None
    if args.floors:
        band = list(fit(arrays([r for r, b in zip(rows, keep.dev_b(rows), strict=True) if not b], names, margins)))
        floors = Path(args.out).with_suffix(".floors.json")
        floors.parent.mkdir(parents=True, exist_ok=True)
        entries = floor_entries((Path(args.floors[0]), Path(args.floors[1])), margins, band)
        floors.write_text(json.dumps(entries, indent=2) + "\n", encoding="utf-8", newline="\n")
    risk = Path(args.risk) if args.risk else None
    result = evaluate(rows, names, margins, floors, risk, args.peak_rss_mb)
    if args.write_shards:
        write_shards(directories, Path(args.write_shards), result)
    keep.write(Path(args.out), result, markdown(result))


if __name__ == "__main__":
    main()

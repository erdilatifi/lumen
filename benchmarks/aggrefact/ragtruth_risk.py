import argparse
import json
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "python"))

import cascade_band
import keep
import premises
import sentence_rules
import ship
from ablation import sentence_ok
from lumen_lab import reference

Scorer = Callable[[dict[str, Any], list[dict[str, Any]]], list[bool]]


def checkable(report: dict[str, Any]) -> list[dict[str, Any]]:
    return [s for s in report["sentences"] if reference.support(s) is not None]


def replayed(sentence: dict[str, Any], margin: float, built: float | None) -> bool:
    if built is not None and abs(built - margin) <= 1e-6:
        return sentence["verdict"] == "supported"
    if built is None or margin > built:
        raise SystemExit(f"reports built at margin {built} cannot be replayed at {margin}")
    if sentence.get("probability") is not None:
        raise SystemExit(f"the reports carry combiner probabilities, so they replay only at their own margin {built}")
    return sentence_ok(sentence, margin)


def product_scorer(margin: float, built: float | None) -> Scorer:
    def score(record: dict[str, Any], rows: list[dict[str, Any]]) -> list[bool]:
        return [replayed(s, margin, built) for s in rows]

    return score


def variant_scorer(selector: premises.Selector) -> Scorer:
    def score(record: dict[str, Any], rows: list[dict[str, Any]]) -> list[bool]:
        doc, question = tuple(record["passages"]), record.get("question") or ""
        claims = [" ".join(selector.splitter.claim(s["text"])) for s in rows]
        return [sentence_ok(selector.sentence(doc, claim, question), selector.margin) for claim in claims]

    return score


def rule_scorer(name: str, cut: float, margin: float, built: float | None) -> Scorer:
    def score(record: dict[str, Any], rows: list[dict[str, Any]]) -> list[bool]:
        today = [replayed(s, margin, built) for s in rows]
        entry = {"pred": int(bool(rows) and all(today)), "sentences": rows}
        if rows and sentence_rules.apply(name, cut, entry, margin):
            return [True] * len(rows)
        return today

    return score


def cascade_scorer(
    accurate: dict[str, dict[str, Any]],
    margins: tuple[float, float],
    built: tuple[float | None, float | None],
    band: list[float],
) -> Scorer:
    def score(record: dict[str, Any], rows: list[dict[str, Any]]) -> list[bool]:
        shown = [s["probability"] if s.get("probability") is not None else s["score"] for s in rows]
        tier = 0
        if cascade_band.escalated(min(shown) if shown else None, *band):
            tier, rows = 1, checkable(accurate[record["id"]])
        return [replayed(s, margins[tier], built[tier]) for s in rows]

    return score


def combiner_scorer(model: dict[str, Any], margin: float, built: float | None) -> Scorer:
    def score(record: dict[str, Any], rows: list[dict[str, Any]]) -> list[bool]:
        if not rows:
            return []
        if any(s.get("signals") is None for s in rows):
            raise SystemExit(f"report {record['id']}: no signals; verify the file written by the requests command")
        verdicts = [
            "supported" if replayed(s, margin, built) else "uncertain" if s["verdict"] == "supported" else s["verdict"]
            for s in rows
        ]
        entry = {
            "pred": 0,
            "score": 0.0,
            "sentences": [{**s, "verdict": v} for s, v in zip(rows, verdicts, strict=True)],
        }
        found = ship.sentences_of({"": {0: {"label": 0, "systems": {"m": entry}}}}, "m")
        p = ship.sentence_probability(model, found)
        return ship.supported_sentences(found, p, model["t_low"], model["t_high"]).tolist()

    return score


def rewrite(report: dict[str, Any], flags: list[bool]) -> dict[str, Any]:
    remaining = iter(flags)
    out = []
    for s in report["sentences"]:
        if reference.support(s) is not None:
            s = {**s, "verdict": "supported" if next(remaining) else "uncertain", "reasons": []}
        out.append(s)
    return {**report, "sentences": out}


def measure(
    records: list[dict[str, Any]],
    reports: list[dict[str, Any]],
    scorer: Scorer,
    backend: str,
    margin: float,
    resamples: int = reference.RESAMPLES,
) -> dict[str, Any]:
    by_id = {str(r["id"]): r for r in records}
    rewritten = [
        rewrite(rep, scorer(by_id[str(rep["id"])], checkable(rep))) for rep in reports if str(rep["id"]) in by_id
    ]
    items = reference.answers(records, rewritten)
    point = reference.curve_point(items, None)
    if not point["released"]:
        raise SystemExit("the scorer released no answer, so there is no risk to report")
    clusters = reference.clusters_of(items)
    return {
        "verifier": {"backend": backend, "uncertain_margin": margin},
        "answers": len(items),
        "verdict_point": {
            **point,
            "risk_ci": reference.estimate(clusters, lambda xs: reference.risk(xs, None), resamples),
        },
    }


def read_json(path: str) -> dict[str, Any]:
    return json.loads(Path(path).read_text(encoding="utf-8"))


def build(args: argparse.Namespace, found: dict[str, Any]) -> tuple[Scorer, str, float]:
    built = found["uncertain_margin"]
    if args.product:
        margin = built if args.margin is None else args.margin
        return product_scorer(margin, built), found["backend"], margin
    if args.variant:
        if not args.backend or not args.splits:
            raise SystemExit("--variant needs --backend and --splits")
        args.variants = [args.variant]
        selectors, meta = premises.selectors(args)
        return (
            variant_scorer(selectors[args.variant]),
            meta[args.variant]["backend"],
            meta[args.variant]["margin"],
        )
    if args.rules:
        result = read_json(args.rules)
        name, margin = result["chosen"], result["margin"]
        return rule_scorer(name, result["rules"][name]["cut"], margin, built), found["backend"], margin
    if args.combiner:
        result = read_json(args.combiner)
        margin = result["margin"]
        if found["backend"] != result["model"]["backend"]:
            raise SystemExit(f"the model is for {result['model']['backend']}, the reports for {found['backend']}")
        return combiner_scorer(result["model"], margin, built), found["backend"], margin
    result = read_json(args.cascade)
    if not args.accurate_reports:
        raise SystemExit("--cascade needs --accurate-reports")
    accurate = reference.read_jsonl(Path(args.accurate_reports))
    other = reference.verifier(accurate)
    scorer = cascade_scorer(
        {str(r["id"]): r for r in accurate},
        (result["margins"][0], result["margins"][1]),
        (built, other["uncertain_margin"]),
        result["band"],
    )
    return scorer, f"{found['backend']}+{other['backend']}", result["margins"][0]


def run_requests(args: argparse.Namespace) -> None:
    reference.baseline_input(Path(args.records))
    rows = [{**reference.request(r), "options": {"signals": True}} for r in reference.read_jsonl(Path(args.records))]
    Path(args.out).write_bytes(reference.jsonl(rows))


def run_measure(args: argparse.Namespace) -> None:
    sha = reference.baseline_input(Path(args.records))
    records = reference.read_jsonl(Path(args.records))
    reports = reference.read_jsonl(Path(args.reports))
    scorer, backend, margin = build(args, reference.verifier(reports))
    name = args.variant or ("product" if args.product else Path(args.rules or args.combiner or args.cascade).stem)
    found = measure(records, reports, scorer, backend, margin)
    point = found["verdict_point"]
    result = {"split": reference.FIT, "records_sha256": sha, "scorer": name, "runs": {name: found}}
    if args.variant:
        result["guards"] = not args.no_guards
    lines = [
        f"# RAGTruth fit release risk, `{name}`",
        "",
        f"Risk **{point['risk']:.4f}** (cap {keep.RISK_CAP}): {point['errors']} of {point['released']} released "
        f"answers carry a labelled hallucination in a sentence shown supported.",
        "",
        f"- {found['answers']} answers, coverage {point['coverage']:.4f}, backend `{backend}`, margin {margin}.",
        f"- 95% cluster bootstrap of the risk: {point['risk_ci']['low']:.4f} to {point['risk_ci']['high']:.4f}.",
    ]
    keep.write(Path(args.out), result, lines)


def main() -> None:
    parser = argparse.ArgumentParser(description="RAGTruth fit release risk of a Python-side scorer")
    commands = parser.add_subparsers(dest="command", required=True)
    asked = commands.add_parser("requests", help="the logged fit requests with signals switched on")
    asked.add_argument("--records", required=True, help="records file of a logged fit read")
    asked.add_argument("--out", required=True)
    asked.set_defaults(func=run_requests)
    measured = commands.add_parser("measure")
    measured.add_argument("--records", required=True, help="records file of a logged fit read")
    measured.add_argument("--reports", required=True, help="product reports over its requests; the fast tier's")
    what = measured.add_mutually_exclusive_group(required=True)
    what.add_argument("--product", action="store_true", help="the reports' own verdicts")
    what.add_argument("--variant", choices=premises.VARIANTS)
    what.add_argument("--rules", help="sentence_rules.py result json")
    what.add_argument("--cascade", help="cascade_band.py result json")
    what.add_argument("--combiner", help="calibrate_tier.py combine result json")
    measured.add_argument("--accurate-reports")
    measured.add_argument("--backend", help="backend directory, for --variant")
    measured.add_argument("--margin", type=float, help="for --variant and --product")
    measured.add_argument("--embedder")
    measured.add_argument("--splits", help="the built lumen-verify `splits` example, for --variant")
    measured.add_argument("--threads", type=int, default=2)
    measured.add_argument("--no-guards", action="store_true", help="for --variant, without the product's blocks")
    measured.add_argument("--out", required=True)
    measured.set_defaults(func=run_measure)
    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()

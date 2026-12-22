import argparse
import copy
import json
import math
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from lumen_lab.pii import corpus, engine, generator, lumen, operate, score
from lumen_lab.pii.worker import fingerprint

TAB_TEST_DOCUMENTS = 127
MAIN = "lumen-main"
OURS = (MAIN, engine.NAME)


def quantile(values: Sequence[float], q: float) -> float:
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, max(0, math.ceil(q * len(ordered)) - 1))]


def latency(docs: Sequence[score.Doc], predictions: dict[str, Any]) -> dict[str, float]:
    per = [predictions[d.id]["ms"] * 1000 / len(d.text) for d in docs if d.id in predictions]
    return {"p50_ms_per_1000_chars": quantile(per, 0.5), "p95_ms_per_1000_chars": quantile(per, 0.95)}


def merge(predictions: Sequence[dict[str, Any]]) -> list[dict[str, Any]]:
    out: dict[str, dict[str, Any]] = {}
    for part in predictions:
        name = part["system"]
        whole = out.get(name)
        if whole is None:
            out[name] = dict(part)
        elif "not_run" in whole:
            continue
        elif "not_run" in part:
            out[name] = dict(part)
        else:
            whole["docs"] = whole["docs"] | part["docs"]
            whole["meta"] = {
                key: max((v for v in (value, part["meta"].get(key)) if v is not None), default=None)
                for key, value in whole["meta"].items()
            }
    return list(out.values())


def load(directory: Path) -> list[dict[str, Any]]:
    return merge([json.loads(f.read_text(encoding="utf-8")) for f in sorted(directory.rglob("*.json"))])


def analyse(docs: Sequence[score.Doc], predictions: Sequence[dict[str, Any]]) -> dict[str, Any]:
    prepared = [score.prepare(d) for d in docs]
    systems: dict[str, Any] = {}
    scores: dict[str, list[score.DocScore]] = {}
    for prediction in predictions:
        name = prediction["system"]
        if "not_run" in prediction:
            systems[name] = {"not_run": prediction["not_run"]}
            continue
        missing = [d.id for d in docs if d.id not in prediction["docs"]]
        if missing:
            raise ValueError(f"{name} has no prediction for {len(missing)} documents")
        other = [d.id for d in docs if prediction["docs"][d.id]["text"] != fingerprint(d.text)]
        if other:
            raise ValueError(f"{name} read other text than is scored in {len(other)} documents, first {other[0]}")
        found = {k: [(s[0], s[1], s[2], s[3]) for s in v["spans"]] for k, v in prediction["docs"].items()}
        if name == engine.NAME:
            point = operate.evaluate(prepared, found, engine.SETTING)
        else:
            point = operate.operating_point(prepared, found)
        scores[name] = score.score_all(prepared, point.setting.apply(found))
        systems[name] = (
            score.report(scores[name])
            | {
                "reaches_precision_floor": point.reaches,
                "setting": {
                    "variant": point.setting.variant,
                    "threshold": point.setting.threshold,
                    "per_label": dict(point.setting.per_label),
                },
            }
            | latency(docs, prediction["docs"])
            | prediction["meta"]
        )
        print(f"scored {name}", flush=True)
    return {"systems": systems} | compare(systems, scores)


def compare(systems: dict[str, Any], scores: dict[str, list[score.DocScore]]) -> dict[str, Any]:
    rivals = sorted(
        (n for n in scores if n not in OURS),
        key=lambda n: (systems[n]["reaches_precision_floor"], systems[n]["primary"]),
        reverse=True,
    )
    out: dict[str, Any] = {
        "precision_floor_reached_by": [n for n in scores if systems[n]["reaches_precision_floor"]],
    }
    if not rivals:
        return out
    best = rivals[0]
    out["best_rival"] = best
    g_test = round(generator.TEST_DOCUMENTS * (1 - 1 / generator.FOREIGN_EVERY))
    if MAIN in scores:
        out["lumen_minus_rival"] = against(scores, MAIN, rivals)
        out["lumen_main_floor_failures"] = operate.floors(systems[MAIN], systems[best], systems[MAIN])
    if engine.NAME in scores:
        out["engine_minus_rival"] = against(scores, engine.NAME, rivals)
        if MAIN in scores:
            out["engine_floor_failures"] = operate.floors(systems[engine.NAME], systems[best], systems[MAIN])
        out["engine_types"] = engine.type_intervals(systems[engine.NAME]["g"]["types"])
        pair = operate.Pair(scores[engine.NAME], scores[best])
        out["engine_power"] = {"pair": [engine.NAME, best]} | operate.power(pair, [g_test, TAB_TEST_DOCUMENTS])
    if len(rivals) > 1:
        pair = operate.Pair(scores[best], scores[rivals[1]])
        out["power"] = {"proxy_pair": [best, rivals[1]]} | operate.power(pair, [g_test, TAB_TEST_DOCUMENTS])
        out["power_sensitivity"] = sensitivity(scores, best, rivals[1:4], g_test)
    return out


def against(scores: dict[str, list[score.DocScore]], ours: str, rivals: Sequence[str]) -> dict[str, Any]:
    paired = {n: operate.interval(operate.Pair(scores[ours], scores[n])) for n in rivals}
    adjusted = operate.holm({n: v["p"] for n, v in paired.items()})
    return {n: v | {"holm_p": adjusted[n]} for n, v in paired.items()}


def half_alone(pair: operate.Pair, index: int) -> operate.Pair:
    half = copy.copy(pair)
    half.parts = [pair.parts[index]]
    return half


def sensitivity(
    scores: dict[str, list[score.DocScore]], best: str, others: Sequence[str], g_test: int
) -> dict[str, Any]:
    pair = operate.Pair(scores[best], scores[others[0]])
    sizes = (g_test, 4 * g_test, 20_000)
    return {
        "g_documents": {
            str(n): operate.power(pair, [n, TAB_TEST_DOCUMENTS])[f"{operate.MIN_DIFFERENCE:.2f}"] for n in sizes
        },
        "half_alone_standard_error": {
            half: operate.power(half_alone(pair, i), [n])["standard_error"]
            for i, (half, n) in enumerate((("g", g_test), ("tab", TAB_TEST_DOCUMENTS)))
        },
        "best_with": {
            other: operate.power(operate.Pair(scores[best], scores[other]), [g_test, TAB_TEST_DOCUMENTS])
            for other in others
        },
    }


def number(value: Any) -> str:
    return "-" if value is None else f"{value:.3f}"


def markdown(result: dict[str, Any]) -> str:
    lines = [
        "| system | primary | G recall | G precision | TAB direct | TAB precision | trap FP/1000 | floor | "
        "p50 / p95 ms per 1000 chars | peak MB | model MB |",
        "|---|---|---|---|---|---|---|---|---|---|---|",
    ]
    for name, row in result["systems"].items():
        if "not_run" in row:
            lines.append(f"| {name} | not run: {row['not_run']} |")
            continue
        g, tab = row.get("g", {}), row.get("tab", {})
        lines.append(
            f"| {name} | {number(row['primary'])} | {number(row['halves'].get('g'))} | {number(g.get('precision'))} | "
            f"{number(row['halves'].get('tab'))} | {number(tab.get('precision'))} | "
            f"{number(g.get('trap_fp_per_1000'))} | {'yes' if row['reaches_precision_floor'] else 'NO'} | "
            f"{row['p50_ms_per_1000_chars']:.1f} / {row['p95_ms_per_1000_chars']:.1f} | "
            f"{number(row.get('peak_mb'))} | {number(row.get('model_mb'))} |"
        )
    extra = {k: v for k, v in result.items() if k != "systems"}
    return "\n".join(lines) + "\n\n```json\n" + json.dumps(extra, indent=2) + "\n```\n"


def main() -> None:
    parser = argparse.ArgumentParser(prog="python -m lumen_lab.pii.run")
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("export", "lumen", "engine", "score"):
        sub = commands.add_parser(name)
        sub.add_argument("--cache", type=Path, required=True)
        sub.add_argument("--documents", type=int, default=generator.VALIDATION_DOCUMENTS)
        sub.add_argument("--tab-documents", type=int)
        sub.add_argument("--out", type=Path, required=True)
    for name in ("lumen", "engine"):
        commands.choices[name].add_argument("--binary", type=Path, required=True)
    commands.choices["score"].add_argument("--predictions", type=Path, required=True)
    args = parser.parse_args()
    docs = corpus.validation(args.cache, args.documents, args.tab_documents)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    if args.command == "export":
        args.out.write_text("".join(json.dumps({"id": d.id, "text": d.text}) + "\n" for d in docs), encoding="utf-8")
    elif args.command == "lumen":
        args.out.write_text(json.dumps(lumen.predict(args.binary, docs)), encoding="utf-8")
    elif args.command == "engine":
        args.out.write_text(json.dumps(engine.predict(args.binary, docs)), encoding="utf-8")
    else:
        result = analyse(docs, load(args.predictions))
        args.out.write_text(json.dumps(result, indent=2), encoding="utf-8")
        args.out.with_suffix(".md").write_text(markdown(result), encoding="utf-8")


if __name__ == "__main__":
    main()

import json
import math
import random
import statistics
from collections.abc import Sequence
from pathlib import Path
from typing import Any
from xml.sax.saxutils import escape

SHARD_FORMAT = "lumen-aggrefact-shard/1"
SUMMARY_FORMAT = "lumen-aggrefact/1"
BOOTSTRAP_ROUNDS = 1000
LENGTH_BUCKETS = (
    ("under 1k chars", 0, 1_000),
    ("1k to 4k", 1_000, 4_000),
    ("4k to 16k", 4_000, 16_000),
    ("over 16k", 16_000, None),
)
SYSTEM_STYLE = {
    "lumen": ("Lumen verifier", "#000000", "circle", True),
    "lumen-margin-0.05": ("Lumen M57 at margin 0.05", "#999999", "square", False),
    "lumen-0.1.2": ("Lumen 0.1.2, before", "#999999", "circle", False),
    "hhem": ("HHEM-2.1-Open", "#000000", "circle", False),
    "minicheck-roberta": ("MiniCheck-RoBERTa-L", "#666666", "square", True),
    "minicheck-flan-t5": ("MiniCheck-Flan-T5-L", "#666666", "square", False),
}


def balanced_accuracy(labels: Sequence[int], predictions: Sequence[int]) -> float | None:
    positives = [p for label, p in zip(labels, predictions, strict=True) if label == 1]
    negatives = [p for label, p in zip(labels, predictions, strict=True) if label == 0]
    if not positives or not negatives:
        return None
    return (sum(positives) / len(positives) + sum(1 - p for p in negatives) / len(negatives)) / 2


def auroc(labels: Sequence[int], scores: Sequence[float]) -> float | None:
    positives = [s for label, s in zip(labels, scores, strict=True) if label == 1]
    negatives = [s for label, s in zip(labels, scores, strict=True) if label == 0]
    if not positives or not negatives:
        return None
    wins = sum((p > n) + 0.5 * (p == n) for p in positives for n in negatives)
    return wins / (len(positives) * len(negatives))


def percentile(values: Sequence[float], q: float) -> float:
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, int(q * len(ordered)))]


def bootstrap(
    labels: Sequence[int], predictions: Sequence[int], reference: Sequence[int] | None = None, seed: int = 0
) -> tuple[float, float] | None:
    rng = random.Random(seed)
    n = len(labels)
    draws = []
    for _ in range(BOOTSTRAP_ROUNDS):
        picks = [rng.randrange(n) for _ in range(n)]
        resampled = [labels[i] for i in picks]
        value = balanced_accuracy(resampled, [predictions[i] for i in picks])
        if value is None:
            continue
        if reference is not None:
            base = balanced_accuracy(resampled, [reference[i] for i in picks])
            if base is None:
                continue
            value = base - value
        draws.append(value)
    if len(draws) < BOOTSTRAP_ROUNDS // 2:
        return None
    return percentile(draws, 0.025), percentile(draws, 0.975)


def read_shards(directory: Path) -> list[dict[str, Any]]:
    shards = [json.loads(p.read_text(encoding="utf-8")) for p in sorted(directory.glob("*.json"))]
    bad = [s.get("subset") for s in shards if s.get("format") != SHARD_FORMAT]
    if bad:
        raise ValueError(f"not an aggrefact shard: {bad}")
    return shards


def merge_parts(parts: list[dict[str, Any]]) -> dict[str, Any]:
    first = parts[0]
    for key in ("dataset", "split", "seed", "n_test"):
        if any(p[key] != first[key] for p in parts):
            raise ValueError(f"{first['subset']}: shards disagree on {key}")
    records: dict[int, dict[str, Any]] = {}
    systems: dict[str, Any] = {}
    peaks: dict[str, int] = {}
    for part in parts:
        systems.update(part["systems"])
        for name in part["systems"]:
            peaks[name] = max(peaks.get(name, 0), part["run"].get("peak_rss_mb", 0))
        for record in part["records"]:
            merged = records.setdefault(record["i"], {**record, "systems": {}})
            merged["systems"].update(record["systems"])
    complete = [r for _, r in sorted(records.items()) if r["systems"].keys() == systems.keys()]
    return {
        **first,
        "systems": systems,
        "records": complete,
        "dropped": len(records) - len(complete),
        "run_ids": sorted({p["run"]["id"] for p in parts}),
        "peak_rss_mb": {name: peak for name, peak in peaks.items() if peak},
    }


def merge_shards(shards: list[dict[str, Any]]) -> list[dict[str, Any]]:
    grouped: dict[str, list[dict[str, Any]]] = {}
    for shard in shards:
        grouped.setdefault(shard["subset"], []).append(shard)
    return [merge_parts(parts) for _, parts in sorted(grouped.items())]


def column(records: list[dict[str, Any]], system: str, key: str) -> list[Any]:
    return [r["systems"][system][key] for r in records]


def latency(records: list[dict[str, Any]], system: str) -> dict[str, float]:
    ms = column(records, system, "ms")
    return {
        "mean_ms": statistics.fmean(ms),
        "p50_ms": percentile(ms, 0.5),
        "p95_ms": percentile(ms, 0.95),
    }


def system_stats(records: list[dict[str, Any]], system: str, reference: str | None) -> dict[str, Any]:
    labels = [r["label"] for r in records]
    predictions = column(records, system, "pred")
    scores = column(records, system, "score")
    errors = sum(1 for e in column(records, system, "error") if e)
    interval = bootstrap(labels, predictions)
    out: dict[str, Any] = {
        "bacc": balanced_accuracy(labels, predictions),
        "bacc_ci": interval,
        "auroc": auroc(labels, scores) if None not in scores else None,
        "errors": errors,
        **latency(records, system),
    }
    if errors:
        answered = [r for r in records if not r["systems"][system]["error"]]
        out["bacc_without_errors"] = balanced_accuracy([r["label"] for r in answered], column(answered, system, "pred"))
    if reference and reference != system:
        gap = bootstrap(labels, predictions, column(records, reference, "pred"))
        ref_bacc = balanced_accuracy(labels, column(records, reference, "pred"))
        out["reference_gap"] = None if ref_bacc is None or out["bacc"] is None else ref_bacc - out["bacc"]
        out["reference_gap_ci"] = gap
    return out


def macro(subsets: dict[str, dict[str, Any]], system: str) -> float | None:
    values = [s["systems"][system]["bacc"] for s in subsets.values()]
    return None if None in values else statistics.fmean(values)


def lumen_breakdown(records: list[dict[str, Any]]) -> dict[str, Any]:
    labels = [r["label"] for r in records]
    predictions = column(records, "lumen", "pred")
    supported = [p for label, p in zip(labels, predictions, strict=True) if label == 1]
    unsupported = [p for label, p in zip(labels, predictions, strict=True) if label == 0]
    first = [(r["label"], (r["systems"]["lumen"].get("verdicts") or ["none"])[0]) for r in records]
    verdicts: dict[str, dict[str, int]] = {}
    for label, verdict in first:
        verdicts.setdefault(verdict, {"supported": 0, "unsupported": 0})["supported" if label else "unsupported"] += 1
    return {
        "recall_supported": sum(supported) / len(supported) if supported else None,
        "recall_unsupported": sum(1 - p for p in unsupported) / len(unsupported) if unsupported else None,
        "multi_sentence_claims": sum(1 for r in records if len(r["systems"]["lumen"].get("verdicts") or []) > 1),
        "first_sentence_verdicts": verdicts,
    }


def length_buckets(records: list[dict[str, Any]], systems: list[str]) -> list[dict[str, Any]]:
    out = []
    for name, low, high in LENGTH_BUCKETS:
        rows = [r for r in records if r["doc_chars"] >= low and (high is None or r["doc_chars"] < high)]
        if not rows:
            continue
        labels = [r["label"] for r in rows]
        entry: dict[str, Any] = {"bucket": name, "n": len(rows)}
        for system in systems:
            entry[system] = {
                "bacc": balanced_accuracy(labels, column(rows, system, "pred")),
                "p50_ms": percentile(column(rows, system, "ms"), 0.5),
                "p95_ms": percentile(column(rows, system, "ms"), 0.95),
            }
        out.append(entry)
    return out


def summarise(shards: list[dict[str, Any]]) -> dict[str, Any]:
    shards = merge_shards(shards)
    systems = [s for s in SYSTEM_STYLE if all(s in sh["systems"] for sh in shards)]
    reference = "lumen" if "lumen" in systems else None
    subsets: dict[str, dict[str, Any]] = {}
    pooled: list[dict[str, Any]] = []
    for shard in shards:
        records = shard["records"]
        pooled += records
        subsets[shard["subset"]] = {
            "n_scored": len(records),
            "n_test": shard["n_test"],
            "dropped": shard["dropped"],
            "run_ids": shard["run_ids"],
            "peak_rss_mb": shard["peak_rss_mb"],
            "positives": sum(r["label"] for r in records),
            "systems": {s: system_stats(records, s, reference) for s in systems},
        }
    first = shards[0]
    return {
        "format": SUMMARY_FORMAT,
        "dataset": first["dataset"],
        "split": first["split"],
        "seed": first["seed"],
        "run": first["run"],
        "run_ids": sorted({i for s in shards for i in s["run_ids"]}),
        "systems": {s: first["systems"][s] for s in systems},
        "subsets": subsets,
        "macro_bacc": {s: macro(subsets, s) for s in systems},
        "latency_all": {s: latency(pooled, s) for s in systems},
        "length_buckets": length_buckets(pooled, systems),
        "lumen": {name: lumen_breakdown(sh["records"]) for name, sh in ((s["subset"], s) for s in shards)}
        if reference
        else {},
    }


def pct(value: float | None) -> str:
    return "n/a" if value is None else f"{100 * value:.1f}"


def interval(value: tuple[float, float] | None) -> str:
    return "" if value is None else f" [{100 * value[0]:.1f}, {100 * value[1]:.1f}]"


def seconds(ms: float) -> str:
    return f"{ms / 1000:.2f}"


def render_markdown(summary: dict[str, Any]) -> str:
    systems = list(summary["systems"])
    names = [SYSTEM_STYLE[s][0] for s in systems]
    run = summary["run"]
    lines = [
        "# LLM-AggreFact head-to-head",
        "",
        f"Label type: measured against the benchmark's human labels. Runs {', '.join(summary['run_ids'])} on "
        f"GitHub-hosted runners such as {run['hardware']}. Test split, seed {summary['seed']}, "
        f"at most {run['max_per_subset'] or 'all'} claims per subset "
        "drawn at random; every system scores the same claims.",
        "",
        "## Balanced accuracy per subset (percent, 95% bootstrap interval)",
        "",
        "| Subset | n | " + " | ".join(names) + " |",
        "| --- | ---: | " + " | ".join("---:" for _ in systems) + " |",
    ]
    for name, subset in summary["subsets"].items():
        cells = [pct(subset["systems"][s]["bacc"]) + interval(subset["systems"][s]["bacc_ci"]) for s in systems]
        lines.append(f"| {name} | {subset['n_scored']} of {subset['n_test']} | " + " | ".join(cells) + " |")
    lines.append("| **Average of subsets** | | " + " | ".join(pct(summary["macro_bacc"][s]) for s in systems) + " |")
    lines += ["", "## Lumen minus each other system, per subset (points of balanced accuracy, paired 95% interval)", ""]
    others = [s for s in systems if s != "lumen"]
    lines += [
        "| Subset | " + " | ".join(SYSTEM_STYLE[s][0] for s in others) + " |",
        "| --- | " + " | ".join("---:" for _ in others) + " |",
    ]
    for name, subset in summary["subsets"].items():
        cells = []
        for s in others:
            gap = subset["systems"][s].get("reference_gap")
            cells.append(
                "n/a" if gap is None else f"{100 * gap:+.1f}{interval(subset['systems'][s].get('reference_gap_ci'))}"
            )
        lines.append(f"| {name} | " + " | ".join(cells) + " |")
    lines += [
        "",
        "## Latency per claim, one claim at a time on CPU (seconds)",
        "",
        "| System | mean | p50 | p95 | errors or timeouts |",
        "| --- | ---: | ---: | ---: | ---: |",
    ]
    for s in systems:
        lat = summary["latency_all"][s]
        errors = sum(sub["systems"][s]["errors"] for sub in summary["subsets"].values())
        lines.append(
            f"| {SYSTEM_STYLE[s][0]} | {seconds(lat['mean_ms'])} | {seconds(lat['p50_ms'])} "
            f"| {seconds(lat['p95_ms'])} | {errors} |"
        )
    failed = [
        f"| {name} | {SYSTEM_STYLE[s][0]} | {sub['systems'][s]['errors']} | {pct(sub['systems'][s]['bacc'])} "
        f"| {pct(sub['systems'][s]['bacc_without_errors'])} |"
        for name, sub in summary["subsets"].items()
        for s in systems
        if sub["systems"][s]["errors"]
    ]
    if failed:
        lines += [
            "",
            "A claim a checker failed on counts as a verdict of unsupported. The effect:",
            "",
            "| Subset | System | errors | balanced accuracy | without the failed claims |",
            "| --- | --- | ---: | ---: | ---: |",
            *failed,
        ]
    lines += [
        "",
        "## By document length",
        "",
        "| Document length | n | " + " | ".join(f"{n} BAcc / p50 s" for n in names) + " |",
        "| --- | ---: | " + " | ".join("---" for _ in systems) + " |",
    ]
    for bucket in summary["length_buckets"]:
        cells = [f"{pct(bucket[s]['bacc'])} / {seconds(bucket[s]['p50_ms'])}" for s in systems]
        lines.append(f"| {bucket['bucket']} | {bucket['n']} | " + " | ".join(cells) + " |")
    if summary["lumen"]:
        lines += [
            "",
            "## Lumen verdicts",
            "",
            "| Subset | catches unsupported | keeps supported | multi-sentence claims |",
            "| --- | ---: | ---: | ---: |",
        ]
        for name, item in summary["lumen"].items():
            lines.append(
                f"| {name} | {pct(item['recall_unsupported'])} | {pct(item['recall_supported'])} "
                f"| {item['multi_sentence_claims']} |"
            )
    return "\n".join(lines) + "\n"


def marker(kind: str, filled: bool, x: float, y: float) -> str:
    fill = "currentColor" if filled else "var(--paper,#fff)"
    if kind == "circle":
        return f'<circle cx="{x:.1f}" cy="{y:.1f}" r="5" fill="{fill}" stroke="currentColor" stroke-width="1.5"/>'
    return (
        f'<rect x="{x - 4.5:.1f}" y="{y - 4.5:.1f}" width="9" height="9" '
        f'fill="{fill}" stroke="currentColor" stroke-width="1.5"/>'
    )


def render_bacc_svg(summary: dict[str, Any]) -> str:
    systems = list(summary["systems"])
    rows = [(name, {s: sub["systems"][s]["bacc"] for s in systems}) for name, sub in summary["subsets"].items()]
    rows.append(("Average", dict(summary["macro_bacc"])))
    low, high = 50.0, 100.0
    left, right, top, step = 170, 720, 56, 28
    width, height = max(right + 30, 40 + 180 * len(systems)), top + step * len(rows) + 50

    def x_of(value: float) -> float:
        return left + (value - low) / (high - low) * (right - left)

    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" '
        'font-family="ui-monospace, Menlo, Consolas, monospace" font-size="12" color="#111" role="img" '
        'aria-label="Balanced accuracy on LLM-AggreFact per subset">',
        f'<rect width="{width}" height="{height}" fill="#fff"/>',
    ]
    for tick in range(50, 101, 10):
        x = x_of(tick)
        out.append(f'<line x1="{x:.1f}" y1="{top - 8}" x2="{x:.1f}" y2="{top + step * len(rows) - 12}" stroke="#ddd"/>')
        out.append(f'<text x="{x:.1f}" y="{top + step * len(rows) + 6}" text-anchor="middle" fill="#444">{tick}</text>')
    out.append(
        f'<text x="{(left + right) / 2:.1f}" y="{top + step * len(rows) + 26}" text-anchor="middle" fill="#444">'
        "balanced accuracy, percent (50 = chance)</text>"
    )
    for index, (name, values) in enumerate(rows):
        y = top + step * index
        weight = ' font-weight="bold"' if name == "Average" else ""
        out.append(f'<text x="{left - 12}" y="{y + 4}" text-anchor="end"{weight}>{escape(name)}</text>')
        for system in systems:
            value = values[system]
            if value is None:
                continue
            _, color, kind, filled = SYSTEM_STYLE[system]
            out.append(f'<g color="{color}">{marker(kind, filled, x_of(100 * value), y)}</g>')
    for index, system in enumerate(systems):
        label, color, kind, filled = SYSTEM_STYLE[system]
        x = 40 + index * 180
        out.append(
            f'<g color="{color}">{marker(kind, filled, x, 20)}</g><text x="{x + 12}" y="24">{escape(label)}</text>'
        )
    out.append("</svg>")
    return "\n".join(out) + "\n"


def render_latency_svg(summary: dict[str, Any]) -> str:
    systems = list(summary["systems"])
    left, right, top, step = 190, 640, 40, 46
    width, height = right + 90, top + step * len(systems) + 44
    top_value = max(summary["latency_all"][s]["p95_ms"] for s in systems) / 1000
    ceiling = 10 ** (int(f"{top_value:e}".split("e")[1]) + 1)
    floor = 0.01

    def x_of(secs: float) -> float:
        return left + (math.log10(max(secs, floor)) - math.log10(floor)) / (math.log10(ceiling) - math.log10(floor)) * (
            right - left
        )

    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" '
        'font-family="ui-monospace, Menlo, Consolas, monospace" font-size="12" color="#111" role="img" '
        'aria-label="Latency per claim on CPU">',
        f'<rect width="{width}" height="{height}" fill="#fff"/>',
    ]
    tick = floor
    while tick <= ceiling * 1.0001:
        x = x_of(tick)
        out.append(
            f'<line x1="{x:.1f}" y1="{top - 10}" x2="{x:.1f}" y2="{top + step * len(systems) - 14}" stroke="#ddd"/>'
        )
        out.append(
            f'<text x="{x:.1f}" y="{top + step * len(systems) + 4}" text-anchor="middle" fill="#444">{tick:g}</text>'
        )
        tick *= 10
    out.append(
        f'<text x="{(left + right) / 2:.1f}" y="{top + step * len(systems) + 28}" text-anchor="middle" fill="#444">'
        "seconds per claim, log scale; bar to p50, tick at p95</text>"
    )
    for index, system in enumerate(systems):
        label, color, _, filled = SYSTEM_STYLE[system]
        lat = summary["latency_all"][system]
        y = top + step * index
        out.append(f'<text x="{left - 12}" y="{y + 4}" text-anchor="end">{escape(label)}</text>')
        fill = color if filled else "#fff"
        out.append(
            f'<rect x="{left}" y="{y - 9}" width="{max(x_of(lat["p50_ms"] / 1000) - left, 1):.1f}" height="18" '
            f'fill="{fill}" stroke="{color}" stroke-width="1.5"/>'
        )
        p95 = x_of(lat["p95_ms"] / 1000)
        out.append(
            f'<line x1="{p95:.1f}" y1="{y - 12}" x2="{p95:.1f}" y2="{y + 12}" stroke="{color}" stroke-width="2"/>'
        )
        out.append(
            f'<text x="{p95 + 8:.1f}" y="{y + 4}" fill="#444">'
            f"{lat['p50_ms'] / 1000:.2f} / {lat['p95_ms'] / 1000:.2f}</text>"
        )
    out.append("</svg>")
    return "\n".join(out) + "\n"


def write_report(shard_dir: Path, out_prefix: Path, chart_dir: Path | None) -> dict[str, Any]:
    summary = summarise(read_shards(shard_dir))
    out_prefix.parent.mkdir(parents=True, exist_ok=True)
    out_prefix.with_suffix(".json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    out_prefix.with_suffix(".md").write_text(render_markdown(summary), encoding="utf-8")
    if chart_dir:
        chart_dir.mkdir(parents=True, exist_ok=True)
        (chart_dir / "aggrefact-bacc.svg").write_text(render_bacc_svg(summary), encoding="utf-8")
        (chart_dir / "aggrefact-latency.svg").write_text(render_latency_svg(summary), encoding="utf-8")
    return summary

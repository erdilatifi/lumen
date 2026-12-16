from __future__ import annotations

import json
import time
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from lumen_lab import backends
from lumen_lab.adapter import export, quant

XENOVA = "Xenova/nli-deberta-v3-xsmall"
XENOVA_REVISION = "2a4f614a701367a02d51389039afc998faeda637"
XENOVA_FILES = {
    "onnx/model.onnx": "2fd05dda1dd5a078b85857dfa23b751a680d8cc621e2450ea6d50d028eaaf104",
    "onnx/model_quantized.onnx": "3fac2500c45c75af42c7711de0d1b93d59577456100208be0dc1f9e8811946b6",
    "tokenizer.json": "a86f883318afa11c8c10466f1bf4efaeb6ded28a52cbe57217a8fa0d0a2a87df",
    "config.json": "ec0bd14cc28640326474399cd61d38ccd52b64900228799d0f81debda8c4bc53",
}


def quantise_stage(source: Path, dest: Path, keep: Sequence[str]) -> None:
    quant.quantise(source, dest, exclude=quant.kept(quant.weighted_nodes(source), set(keep)))


BLOCKWISE: dict[str, dict[str, Any]] = {
    "block32_int8_compute": {"block": 32, "accuracy": 4},
    "block32_fp32_compute": {"block": 32, "accuracy": None},
    "block128_int8_compute": {"block": 128, "accuracy": 4},
    "block32_int8_compute_gather": {"block": 32, "accuracy": 4, "gather": True},
}


def run(
    base_folder: Path,
    work: Path,
    pairs: Sequence[tuple[str, str]],
    confirm: Sequence[tuple[str, str]],
    search: bool = True,
) -> dict[str, Any]:
    work.mkdir(parents=True, exist_ok=True)
    config = json.loads((base_folder / "config.json").read_text(encoding="utf-8"))
    scorer = export.Scorer(base_folder / "tokenizer.json", backends.supported_label(config))
    fp32 = work / "fp32.onnx"
    memory: dict[str, int] = {}
    _, memory["export"] = quant.in_child(export.export_stage, base_folder, None, fp32)
    _, memory["quantise_all"] = quant.in_child(quantise_stage, fp32, work / "all.onnx", ())
    _, memory["parity_fp32"] = quant.in_child(
        export.scores_stage, fp32, base_folder / "tokenizer.json", scorer.index, pairs[:20]
    )

    def probs(path: Path) -> list[float]:
        return export.probabilities(path, scorer, pairs)

    reference, fp32_seconds = quant.timed(probs, fp32)
    nodes = quant.weighted_nodes(fp32)
    groups = quant.groups(nodes)
    variants: dict[str, dict[str, Any]] = {}
    seconds: dict[str, float] = {"fp32": round(fp32_seconds, 2)}

    def measure(name: str, **options: Any) -> float:
        path = work / f"variant-{len(variants)}.onnx"
        quant.quantise(fp32, path, **options)
        values, spent = quant.timed(probs, path)
        variants[name] = {"max_gap": round(quant.gap(reference, values), 6), "seconds": round(spent, 2)}
        variants[name]["megabytes"] = round(path.stat().st_size / 1e6, 1)
        path.unlink()
        return float(variants[name]["max_gap"])

    measure("all")
    measure("all_reduce_range", reduce_range=True)
    measure("matmul_only", gather=False)
    blockwise: dict[str, Any] = {}
    for name, options in BLOCKWISE.items():
        path = work / f"{name}.onnx"
        quant.blockwise(fp32, path, **options)
        values, spent = quant.timed(probs, path)
        blockwise[name] = {
            **options,
            "selection": {**export.parity(reference, values), "seconds": round(spent, 2)},
            "confirmation": checked_on(fp32, path, scorer, confirm),
            "megabytes": round(path.stat().st_size / 1e6, 1),
        }
        path.unlink()
    checked = {"all": confirmation(fp32, work / "confirm.onnx", scorer, confirm, [])}
    steps: list[dict[str, Any]] = []
    fine: dict[str, Any] = {}
    if search:
        for group, members in groups.items():
            measure(f"only:{group}", only=members)
        calls = {"n": 0}

        def exclude(keep: Sequence[str]) -> float:
            calls["n"] += 1
            return measure(f"greedy:{calls['n']}", exclude=keep)

        steps = quant.greedy(nodes, exclude, export.MAX_GAP, list(groups))
        fine = quant.ranked(nodes, exclude, export.MAX_GAP)
        chosen = quant.kept(nodes, set(fine["steps"][-1]["keep_fp32"]), quant.unit_of)
        checked["chosen"] = confirmation(fp32, work / "confirm.onnx", scorer, confirm, chosen)
    xenova = reference_gaps(work / "xenova", base_folder, pairs, reference)
    return {
        "pairs": len(pairs),
        "max_tokens": export.MAX_TOKENS,
        "groups": {g: len(m) for g, m in groups.items()},
        "peak_rss_bytes": memory,
        "seconds_fp32": seconds["fp32"],
        "variants": variants,
        "blockwise": blockwise,
        "greedy": steps,
        "units": fine,
        "confirmation": {"pairs": len(confirm), **checked},
        "xenova": xenova,
    }


def confirmation(
    fp32: Path, dest: Path, scorer: export.Scorer, pairs: Sequence[tuple[str, str]], exclude: Sequence[str]
) -> dict[str, Any]:
    quant.quantise(fp32, dest, exclude=exclude)
    result = checked_on(fp32, dest, scorer, pairs)
    dest.unlink()
    return result


def checked_on(fp32: Path, other: Path, scorer: export.Scorer, pairs: Sequence[tuple[str, str]]) -> dict[str, Any]:
    reference, fp32_seconds = quant.timed(lambda p: export.probabilities(p, scorer, pairs), fp32)
    values, seconds = quant.timed(lambda p: export.probabilities(p, scorer, pairs), other)
    return {**export.parity(reference, values), "seconds": round(seconds, 2), "seconds_fp32": round(fp32_seconds, 2)}


def reference_gaps(
    folder: Path, base_folder: Path, pairs: Sequence[tuple[str, str]], ours: Sequence[float]
) -> dict[str, Any]:
    backends.fetch_files(XENOVA, XENOVA_REVISION, XENOVA_FILES, folder)
    config = json.loads((folder / "config.json").read_text(encoding="utf-8"))
    scorer = export.Scorer(folder / "tokenizer.json", backends.supported_label(config))
    started = time.perf_counter()
    fp32 = export.probabilities(folder / "onnx/model.onnx", scorer, pairs)
    int8 = export.probabilities(folder / "onnx/model_quantized.onnx", scorer, pairs)
    return {
        "shipped_int8_vs_its_fp32": round(quant.gap(fp32, int8), 6),
        "shipped_int8_vs_our_fp32": round(quant.gap(ours, int8), 6),
        "their_fp32_vs_our_fp32": round(quant.gap(ours, fp32), 6),
        "seconds_both": round(time.perf_counter() - started, 2),
    }

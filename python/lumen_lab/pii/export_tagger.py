from __future__ import annotations

import argparse
import json
import os
import platform
import re
import shutil
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from functools import partial
from importlib.metadata import version
from pathlib import Path
from typing import Any

import yaml

from lumen_lab import backends
from lumen_lab.adapter import quant
from lumen_lab.pii import tagger
from lumen_lab.pii.worker import Found

LIMITS = {"model_mb": 200.0, "peak_mb": 700.0, "p95_ms_per_1000_chars": 400.0}
EXACT_GAP = 0.001
LONG = 3
SENTENCES = (
    "Please send the signed form to Margaret Holloway at margaret.holloway@example.org before Friday.",
    "The patient, Tobias Lindqvist, was born on 14 March 1962 and lives at 27 Alder Lane, Portsmouth.",
    "Call Priya Raman on +1 (555) 013-4477 if the delivery to 902 Quarry Road is late.",
    "The build failed twice because the cache was full, and nobody had cleared it since the last release.",
    "Customer Daniel Okafor paid with card 4111 1111 1111 1111 from the address 203.0.113.24.",
)


@dataclass(frozen=True)
class Candidate:
    repo: str
    revision: str
    licence: str
    dataset: str
    dataset_licence: str
    files: Mapping[str, str]


CANDIDATES = {
    "openmed-small": Candidate(
        "OpenMed/OpenMed-PII-SuperClinical-Small-44M-v1",
        "a2360d3f42526fc660ac3b2b2301e1c2d94eba61",
        "apache-2.0",
        "nvidia/Nemotron-PII",
        "cc-by-4.0",
        {
            "README.md": "5853b4128cfa27a637b06c818ca047578fd04ad4483af2c920c5a49bfa7a042c",
            "config.json": "d3b7560125aa572134f4c6be5f29101776e46710576abaec3f1c1d41fb791804",
            "tokenizer_config.json": "e6c4c771911c211618a2d46488dc7e9e499f051773cd4ff4faeca6fe55fdf569",
            "tokenizer.json": "b10b7a38aab2e62572ac50a805095f1fb9d7096d9a9384f5ca2d9b4457c84b33",
            "model.safetensors": "bf896f393c7c4ee5f2c6f618dca2333f10b921c369e09a76e9f8127e0da13606",
        },
    ),
    "ettin-68m": Candidate(
        "kalyan-ks/ettin-68m-nemotron-pii",
        "7d166a6dcb6c2966d45dde4b9ae851f7dc37ecb0",
        "mit",
        "nvidia/Nemotron-PII",
        "cc-by-4.0",
        {
            "README.md": "68fd241bdf5b56b0b1788d240b82b1ad639ce4afd91bca26815a7ea968f0cdf1",
            "config.json": "7706ce97e86e93bba7718591de4d2fc9e78cfcbc72eb98ddfdbce83fcf638150",
            "tokenizer_config.json": "41bf10324e96b85f83e4f672f45ad17751e61e93feb575671d3572ea63a39f9c",
            "tokenizer.json": "c7a995f78d60cc3c253902f4b5becfe2f9d0b44f78e6e2f81a343a0cb71789e6",
            "model.safetensors": "8686387e885e536fa81fa84cebc56c78593004496f4fa593b25cc329bb237cbf",
        },
    ),
}


def card_header(card: str) -> dict[str, Any]:
    parts = card.split("---\n", 2)
    header = yaml.safe_load(parts[1]) if len(parts) == 3 and not parts[0].strip() else None
    return header if isinstance(header, dict) else {}


def check_card(candidate: Candidate, card: str) -> None:
    header = card_header(card)
    if header.get("license") != candidate.licence:
        raise ValueError(f"{candidate.repo}: the card says licence {header.get('license')}, not {candidate.licence}")
    if header.get("datasets") != [candidate.dataset]:
        raise ValueError(f"{candidate.repo}: the card names the training data {header.get('datasets')}")


def load_upstream(upstream: Path) -> Any:
    import transformers

    return transformers.AutoModelForTokenClassification.from_pretrained(
        upstream, use_safetensors=True, attn_implementation="eager", **backends.load_kwargs()
    ).eval()


def onnx_export(model: Any, path: Path) -> None:
    import torch

    ids = torch.ones((2, 8), dtype=torch.long)
    with torch.no_grad():
        torch.onnx.export(
            model,
            (ids, torch.ones_like(ids)),
            str(path),
            input_names=["input_ids", "attention_mask"],
            output_names=["logits"],
            dynamic_axes={name: {0: "batch", 1: "seq"} for name in ("input_ids", "attention_mask", "logits")},
            opset_version=backends.OPSET,
            dynamo=False,
        )


def upstream_spans(model: Any, upstream: Path, sentences: Sequence[str]) -> list[list[Found]]:
    import transformers

    pipeline = transformers.pipeline(
        "token-classification",
        model=model,
        tokenizer=transformers.AutoTokenizer.from_pretrained(upstream, trust_remote_code=False),
        aggregation_strategy="simple",
    )
    return [
        [(int(e["start"]), int(e["end"]), float(e["score"]), str(e["entity_group"])) for e in pipeline(text)]
        for text in sentences
    ]


def write_sums(folder: Path) -> dict[str, str]:
    sums = {name: backends.sha256(folder / name) for name in tagger.FILES}
    (folder / "SHA256SUMS").write_text("".join(f"{v}  {k}\n" for k, v in sums.items()), encoding="utf-8", newline="\n")
    return sums


def dynamic(source: Path, dest: Path) -> None:
    quant.quantise(source, dest)


def blocks(source: Path, dest: Path) -> None:
    quant.blockwise(source, dest, gather=True)


def staged(source: Path, dest: Path, layers: Callable[[Path, Path], None], cell: int | None = None) -> None:
    middle = dest.with_suffix(".staged.onnx")
    try:
        layers(source, middle)
        quant.tables(middle, dest, cell)
    finally:
        middle.unlink(missing_ok=True)


def rows_blocks(source: Path, dest: Path) -> None:
    staged(source, dest, quant.blockwise)


def cells_blocks(source: Path, dest: Path) -> None:
    staged(source, dest, quant.blockwise, 32)


def rows_wide(source: Path, dest: Path) -> None:
    staged(source, dest, partial(quant.blockwise, block=128))


def rows_dynamic(source: Path, dest: Path) -> None:
    staged(source, dest, partial(quant.quantise, reduce_range=True, gather=False))


RECIPES: dict[str, tuple[Callable[[Path, Path], None], str]] = {
    "dynamic": (dynamic, "dynamic int8 per channel for MatMul and Gather"),
    "blocks": (blocks, "MatMulNBits 8-bit in blocks of 32 at accuracy level 4, dynamic int8 for Gather"),
    "rows-blocks": (
        rows_blocks,
        "MatMulNBits 8-bit in blocks of 32 at accuracy level 4, int8 embeddings scaled per row",
    ),
    "cells-blocks": (
        cells_blocks,
        "MatMulNBits 8-bit in blocks of 32 at accuracy level 4, int8 embeddings scaled per 32 values of a row",
    ),
    "rows-wide": (rows_wide, "MatMulNBits 8-bit in blocks of 128 at accuracy level 4, int8 embeddings scaled per row"),
    "rows-dynamic": (
        rows_dynamic,
        "dynamic int8 per channel with reduced range for MatMul, int8 embeddings scaled per row",
    ),
}


def export(
    name: str,
    work: Path,
    dest: Path,
    sentences: Sequence[str] = SENTENCES,
    recipes: Sequence[str] = tuple(RECIPES),
) -> list[dict[str, Any]]:
    candidate = CANDIDATES[name]
    upstream = work / name / "upstream"
    backends.fetch_files(candidate.repo, candidate.revision, candidate.files, upstream)
    check_card(candidate, (upstream / "README.md").read_text(encoding="utf-8"))
    source = {
        "repo": candidate.repo,
        "revision": candidate.revision,
        "licence": candidate.licence,
        "training_data": {"dataset": candidate.dataset, "licence": candidate.dataset_licence},
        "upstream_sha256": dict(candidate.files),
    }
    return convert(name, source, upstream, work / name, dest, sentences, recipes)


def convert(
    name: str,
    source: Mapping[str, Any],
    upstream: Path,
    work: Path,
    dest: Path,
    sentences: Sequence[str],
    recipes: Sequence[str] = tuple(RECIPES),
) -> list[dict[str, Any]]:
    labels = tagger.label_map(json.loads((upstream / "config.json").read_text(encoding="utf-8")))
    model = load_upstream(upstream)
    full = work / "fp32.onnx"
    onnx_export(model, full)
    probes = [*sentences, " ".join(list(sentences) * LONG)]
    reference = upstream_spans(model, upstream, probes)
    del model
    records = []
    exact: list[list[Found]] = []
    whole: list[list[Found]] = []
    for recipe in recipes:
        quantise, description = RECIPES[recipe]
        folder = dest / f"{name}-{recipe}"
        folder.mkdir(parents=True, exist_ok=True)
        for file in ("tokenizer.json", "config.json"):
            shutil.copyfile(upstream / file, folder / file)
        quantise(full, folder / "model.onnx")
        if not exact:
            wide = tagger.Tagger(folder, full)
            if not wide.fits(probes[-1]):
                raise ValueError("the long probe does not fit the token limit")
            whole = [wide.one(text) for text in probes]
            exact = [wide(text) for text in sentences]
            del wide
        narrow = tagger.Tagger(folder)
        record = {
            "name": folder.name,
            "source": dict(source),
            "sha256": write_sums(folder),
            "recipe": {
                "name": recipe,
                "opset": backends.OPSET,
                "dynamic_axes": ["batch", "seq"],
                "quantisation": description,
                "versions": {p: version(p) for p in ("torch", "transformers", "onnx", "onnxruntime", "tokenizers")},
            },
            "labels": len(labels),
            "fp32_mb": full.stat().st_size / 1e6,
            "exported_on": machine(),
            "fp32_against_upstream": tagger.agreement(reference, whole, 0.0),
            "int8_against_fp32": tagger.agreement(exact, [narrow(text) for text in sentences], tagger.THRESHOLD),
        }
        (folder / "tagger.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8", newline="\n")
        records.append(record)
    return records


def machine() -> dict[str, Any]:
    path = Path("/proc/cpuinfo")
    text = path.read_text(encoding="utf-8") if path.exists() else ""
    model = next((line.split(":", 1)[1].strip() for line in text.splitlines() if line.startswith("model name")), None)
    return {
        "cpu": model or platform.processor(),
        "cores": os.cpu_count(),
        "vnni": bool(re.search(r"\bavx(512)?_vnni\b", text)) if text else None,
    }


def reproduces(record: Mapping[str, Any]) -> bool:
    upstream = record["fp32_against_upstream"]
    return not upstream["differences"] and upstream["max_score_gap"] <= EXACT_GAP


def agrees(record: Mapping[str, Any]) -> bool:
    return not record["int8_against_fp32"]["differences"]


def verify(folder: Path) -> None:
    for line in (folder / "SHA256SUMS").read_text(encoding="utf-8").splitlines():
        expected, name = line.split("  ", 1)
        if backends.sha256(folder / name) != expected:
            raise ValueError(f"{name} does not match SHA256SUMS")


def limits(measured: Mapping[str, float | None]) -> dict[str, bool]:
    return {k: (value := measured[k]) is not None and value <= limit for k, limit in LIMITS.items()}


def summary(rows: Sequence[dict[str, str]], result: Mapping[str, Any], record: Mapping[str, Any]) -> dict[str, Any]:
    from lumen_lab.pii.run import quantile

    per = [result["docs"][r["id"]]["ms"] * 1000 / len(r["text"]) for r in rows]
    measured = dict(result["meta"]) | {
        "p50_ms_per_1000_chars": quantile(per, 0.5),
        "p95_ms_per_1000_chars": quantile(per, 0.95),
    }
    within = limits(measured) | {"int8_agrees": agrees(record), "fp32_reproduces_upstream": reproduces(record)}
    return {
        "name": result["system"],
        "sha256": record["sha256"]["model.onnx"],
        "documents": len(rows),
        "characters": sum(len(r["text"]) for r in rows),
        "measured_on": machine(),
        "measured": measured,
        "limits": LIMITS,
        "int8_against_fp32": record["int8_against_fp32"],
        "passes": within,
        "eligible": all(within.values()),
    }


def markdown(results: Sequence[Mapping[str, Any]]) -> str:
    lines = [
        "| tagger | int8 MB | peak MB | p50 / p95 ms per 1000 chars | "
        "int8 against 32-bit: spans, differences, largest score gap | eligible |",
        "|---|---|---|---|---|---|",
    ]
    for result in results:
        m, small = result["measured"], result["int8_against_fp32"]
        peak = "-" if m["peak_mb"] is None else f"{m['peak_mb']:.0f}"
        lines.append(
            f"| {result['name']} | {m['model_mb']:.1f} | {peak} | "
            f"{m['p50_ms_per_1000_chars']:.1f} / {m['p95_ms_per_1000_chars']:.1f} | "
            f"{small['spans']}, {len(small['differences'])}, {small['max_score_gap']:.4f} | "
            f"{'yes' if result['eligible'] else 'NO'} |"
        )
    return "\n".join(lines) + "\n"


def measure(folder: Path, docs: Path, out: Path) -> dict[str, Any]:
    verify(folder)
    record = json.loads((folder / "tagger.json").read_text(encoding="utf-8"))
    rows = [json.loads(line) for line in docs.read_text(encoding="utf-8").splitlines()]
    result = tagger.tag(record["name"], folder, rows)
    measured = summary(rows, result, record)
    out.mkdir(parents=True, exist_ok=True)
    (out / f"spans-{record['name']}.json").write_text(json.dumps(result), encoding="utf-8")
    (out / f"measured-{record['name']}.json").write_text(json.dumps(measured, indent=2) + "\n", encoding="utf-8")
    return measured


def main() -> None:
    parser = argparse.ArgumentParser(prog="python -m lumen_lab.pii.export_tagger")
    commands = parser.add_subparsers(dest="command", required=True)
    build = commands.add_parser("export")
    build.add_argument("name", choices=sorted(CANDIDATES))
    build.add_argument("--work", type=Path, required=True)
    build.add_argument("--dest", type=Path, required=True)
    build.add_argument("--recipes", nargs="+", choices=list(RECIPES), default=list(RECIPES))
    time = commands.add_parser("measure")
    time.add_argument("folder", type=Path)
    time.add_argument("--docs", type=Path, required=True)
    time.add_argument("--out", type=Path, required=True)
    table = commands.add_parser("table")
    table.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.command == "export":
        records = export(args.name, args.work, args.dest, recipes=args.recipes)
        print(json.dumps(records, indent=2))
        if not all(reproduces(r) for r in records):
            raise SystemExit("the 32-bit export does not reproduce the upstream model")
    elif args.command == "measure":
        print(json.dumps(measure(args.folder, args.docs, args.out), indent=2))
    else:
        results = [json.loads(f.read_text(encoding="utf-8")) for f in sorted(args.out.glob("measured-*.json"))]
        text = markdown(results)
        (args.out / "measured.md").write_text(text, encoding="utf-8")
        print(text)


if __name__ == "__main__":
    main()

from __future__ import annotations

import argparse
import json
import re
import shutil
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

import numpy as np

from lumen_lab import backends
from lumen_lab.adapter import quant
from lumen_lab.pii import export_tagger, tagger
from lumen_lab.pii.worker import Found

LAYER = re.compile(r"/layer\.(\d+)/")


def parts(path: Path) -> dict[str, list[str]]:
    nodes = quant.weighted_nodes(path)
    products = quant.matmul_nodes(path)
    out = {"embeddings": [n for n in nodes if n not in products]}
    inside = [n for n in nodes if n in products]
    out["all layers"] = inside
    for name in inside:
        layer = LAYER.search(name)
        out.setdefault(f"layer {layer[1]}" if layer else "outside the layers", []).append(name)
        if layer:
            out.setdefault(f"every {quant.unit_of(name[layer.end() :])}", []).append(name)
    return {k: v for k, v in out.items() if v}


def partial(source: Path, dest: Path, names: Sequence[str], accuracy: int | None = 4) -> None:
    products = quant.matmul_nodes(source)
    if all(n in products for n in names):
        quant.blockwise(source, dest, accuracy=accuracy, exclude=sorted(products - set(names)))
    else:
        quant.quantise(source, dest, only=names)


def tokens(model: tagger.Tagger, text: str) -> list[dict[str, Any]]:
    encoded = model.tokenizer.encode(text)
    inputs = {
        "input_ids": np.array([encoded.ids], dtype=np.int64),
        "attention_mask": np.array([encoded.attention_mask], dtype=np.int64),
    }
    scores = tagger.softmax(model.session.run(None, inputs)[0][0])
    return [
        {"start": a, "end": b, "label": model.labels[int(row.argmax())], "score": round(float(row.max()), 5)}
        for row, (a, b), special in zip(scores, encoded.offsets, encoded.special_tokens_mask, strict=True)
        if not special
    ]


def score_of(found: Sequence[Found], span: Sequence[Any]) -> float | None:
    return next((round(s[2], 5) for s in found if [s[0], s[1], s[3]] == list(span)), None)


def shift(exact: Sequence[Sequence[Mapping[str, Any]]], other: Sequence[Sequence[Mapping[str, Any]]]) -> dict[str, Any]:
    pairs = [(a, b) for x, y in zip(exact, other, strict=True) for a, b in zip(x, y, strict=True)]
    gaps = [abs(a["score"] - b["score"]) for a, b in pairs if a["label"] == b["label"]]
    return {
        "tokens": len(pairs),
        "labels_changed": sum(a["label"] != b["label"] for a, b in pairs),
        "mean_gap": round(sum(gaps) / len(gaps), 5) if gaps else None,
        "largest_gap": round(max(gaps), 5) if gaps else None,
    }


def loss(folder: Path, work: Path, sentences: Sequence[str]) -> dict[str, Any]:
    full = work / "fp32.onnx"
    wide = tagger.Tagger(folder, full)
    exact_spans = [wide(text) for text in sentences]
    exact_tokens = [tokens(wide, text) for text in sentences]
    del wide
    shipped = tagger.Tagger(folder)
    whole_spans = [shipped(text) for text in sentences]
    whole_tokens = [tokens(shipped, text) for text in sentences]
    del shipped
    lost = tagger.agreement(exact_spans, whole_spans, tagger.THRESHOLD)["differences"]
    seen = sorted({d[0] for d in lost})
    out: dict[str, Any] = {
        "name": folder.name,
        "measured_on": export_tagger.machine(),
        "differences": [
            {
                "sentence": d[0],
                "span": d[1:],
                "exact": score_of(exact_spans[d[0]], d[1:]),
                "int8": score_of(whole_spans[d[0]], d[1:]),
            }
            for d in lost
        ],
        "spans": {str(i): {"exact": exact_spans[i], "int8": whole_spans[i]} for i in seen},
        "tokens": {str(i): {"exact": exact_tokens[i], "int8": whole_tokens[i]} for i in seen},
        "whole": shift(exact_tokens, whole_tokens),
        "alone": {},
    }
    groups = parts(full)
    builds: list[tuple[str, list[str], int | None]] = [(k, v, 4) for k, v in groups.items()]
    builds.append(("all layers, weights only", groups["all layers"], None))
    for name, names, accuracy in builds:
        path = work / "partial.onnx"
        partial(full, path, names, accuracy)
        model = tagger.Tagger(folder, path)
        found = [model(text) for text in sentences]
        out["alone"][name] = {
            "nodes": len(names),
            "lost": [score_of(found[d[0]], d[1:]) for d in lost],
            **shift(exact_tokens, [tokens(model, text) for text in sentences]),
        }
        del model
        path.unlink()
    return out


def markdown(result: Mapping[str, Any]) -> str:
    def shown(value: float | None) -> str:
        return "-" if value is None else f"{value:.4f}"

    lost = result["differences"]
    heads = [f"{d['span'][2]} {d['span'][0]}-{d['span'][1]}" for d in lost]
    lines = [
        "| only this part in int8 | nodes | "
        + "".join(f"{h} | " for h in heads)
        + "labels changed | mean gap | largest |",
        "|---|---|" + "---|" * (len(heads) + 3),
        "| nothing (32-bit) | 0 | " + "".join(f"{shown(d['exact'])} | " for d in lost) + "0 | 0 | 0 |",
        "| everything | | "
        + "".join(f"{shown(d['int8'])} | " for d in lost)
        + f"{result['whole']['labels_changed']} | {shown(result['whole']['mean_gap'])} | "
        + f"{shown(result['whole']['largest_gap'])} |",
    ]
    for name, row in result["alone"].items():
        lines.append(
            f"| {name} | {row['nodes']} | "
            + "".join(f"{shown(v)} | " for v in row["lost"])
            + f"{row['labels_changed']} | {shown(row['mean_gap'])} | {shown(row['largest_gap'])} |"
        )
    return "\n".join(lines) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(prog="python -m lumen_lab.pii.tagger_loss")
    parser.add_argument("name", choices=sorted(export_tagger.CANDIDATES))
    parser.add_argument("--work", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    candidate = export_tagger.CANDIDATES[args.name]
    upstream = args.work / "upstream"
    backends.fetch_files(candidate.repo, candidate.revision, candidate.files, upstream)
    folder = args.work / f"{args.name}-blocks"
    folder.mkdir(parents=True, exist_ok=True)
    for file in ("tokenizer.json", "config.json"):
        shutil.copyfile(upstream / file, folder / file)
    export_tagger.onnx_export(export_tagger.load_upstream(upstream), args.work / "fp32.onnx")
    export_tagger.blocks(args.work / "fp32.onnx", folder / "model.onnx")
    result = loss(folder, args.work, export_tagger.SENTENCES)
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / f"loss-{args.name}.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    text = markdown(result)
    (args.out / f"loss-{args.name}.md").write_text(text, encoding="utf-8")
    print(text)


if __name__ == "__main__":
    main()

from __future__ import annotations

import json
from collections.abc import Sequence
from pathlib import Path
from typing import Any

import numpy as np
from numpy.typing import NDArray

from lumen_lab import backends
from lumen_lab.adapter.model import REPO, REVISION, Base, encode

MIN_SPEARMAN = 0.99
MAX_GAP = 0.03
MAX_TOKENS = 512
THRESHOLDS = {"supported": 0.5, "partial": 0.2}
MARGIN = 0.36


def onnx_export(model: Any, path: Path) -> None:
    import torch

    model.eval()
    ids = torch.ones((2, 8), dtype=torch.long)
    torch.onnx.export(
        model,
        (ids, torch.ones_like(ids)),
        str(path),
        input_names=["input_ids", "attention_mask"],
        output_names=["logits"],
        dynamic_axes={"input_ids": {0: "batch", 1: "seq"}, "attention_mask": {0: "batch", 1: "seq"}},
        opset_version=backends.OPSET,
        dynamo=False,
    )


def quantise(source: Path, dest: Path) -> None:
    from onnxruntime.quantization import QuantType, quantize_dynamic

    quantize_dynamic(str(source), str(dest), per_channel=True, weight_type=QuantType.QInt8)


def probabilities(onnx: Path, base: Base, pairs: Sequence[tuple[str, str]]) -> NDArray[np.float64]:
    import onnxruntime

    session = onnxruntime.InferenceSession(str(onnx), providers=["CPUExecutionProvider"])
    out = []
    for pair in pairs:
        ids, mask = encode(base.tokenizer, [pair])
        logits = np.asarray(
            session.run(["logits"], {"input_ids": ids.numpy(), "attention_mask": mask.numpy()})[0], dtype=np.float64
        )[0]
        shifted = np.exp(logits - logits.max())
        out.append(shifted[base.supported_index] / shifted.sum())
    return np.array(out)


def ranks(values: NDArray[np.float64]) -> NDArray[np.float64]:
    _, inverse, counts = np.unique(values, return_inverse=True, return_counts=True)
    ends = np.cumsum(counts)
    return np.asarray((ends - (counts - 1) / 2)[inverse], dtype=np.float64)


def parity(fp32: NDArray[np.float64], int8: NDArray[np.float64]) -> dict[str, Any]:
    a, b = ranks(fp32), ranks(int8)
    spearman = float(np.corrcoef(a, b)[0, 1]) if a.std() and b.std() else float(np.array_equal(a, b))
    gap = float(np.abs(fp32 - int8).max())
    return {
        "pairs": len(fp32),
        "spearman": spearman,
        "max_gap": gap,
        "passed": spearman >= MIN_SPEARMAN and gap <= MAX_GAP,
    }


def backend_dir(
    base: Base,
    base_folder: Path,
    model: Any,
    dest: Path,
    name: str,
    probes: Sequence[tuple[str, str]],
    adapter: dict[str, Any],
) -> dict[str, Any]:
    if not probes:
        raise ValueError("parity needs probe pairs")
    dest.mkdir(parents=True, exist_ok=True)
    fp32, int8 = dest / "model.fp32.onnx", dest / "model.onnx"
    onnx_export(model, fp32)
    quantise(fp32, int8)
    result = parity(probabilities(fp32, base, probes), probabilities(int8, base, probes))
    fp32.unlink()
    for extra in dest.glob("model.fp32.onnx*"):
        extra.unlink()
    tokenizer = json.loads((base_folder / "tokenizer.json").read_text(encoding="utf-8"))
    pad_id = int(base.config.get("pad_token_id") or 0)
    pad_token = next((t["content"] for t in tokenizer.get("added_tokens", []) if t["id"] == pad_id), "[PAD]")
    (dest / "tokenizer.json").write_text(json.dumps(backends.padded(tokenizer, pad_id, pad_token)), encoding="utf-8")
    (dest / "config.json").write_text(json.dumps(base.config, indent=2), encoding="utf-8")
    record = {
        "name": name,
        "input": "pair",
        "template": None,
        "output": "sequence",
        "supported_index": base.supported_index,
        "max_tokens": MAX_TOKENS,
        "thresholds": THRESHOLDS,
        "margin": MARGIN,
        "licence": "Apache-2.0",
        "source": f"https://huggingface.co/{REPO}",
        "revision": REVISION,
        "onnx_sha256": backends.sha256(int8),
        "adapter": {**adapter, "parity": result},
    }
    (dest / "backend.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    return record

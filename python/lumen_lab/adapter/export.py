from __future__ import annotations

import json
import time
from collections.abc import Sequence
from pathlib import Path
from typing import Any

import numpy as np
from numpy.typing import NDArray

from lumen_lab import backends
from lumen_lab.adapter import quant
from lumen_lab.adapter.model import REPO, REVISION

MIN_SPEARMAN = 0.99
MAX_GAP = 0.03
MAX_TOKENS = 512
THRESHOLDS = {"supported": 0.5, "partial": 0.2}
MARGIN = 0.36
BLOCK = 32
ACCURACY_LEVEL = 4
QUANTISED = {"weights": "int8", "block": BLOCK, "op": "MatMulNBits", "accuracy_level": ACCURACY_LEVEL}


def onnx_export(model: Any, path: Path) -> None:
    import torch

    model.eval()
    ids = torch.ones((2, 8), dtype=torch.long)
    with torch.no_grad():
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
    quant.blockwise(source, dest, BLOCK, ACCURACY_LEVEL)


class Scorer:
    def __init__(self, tokenizer: Path, index: int, max_tokens: int = MAX_TOKENS) -> None:
        import tokenizers

        self.tokenizer = tokenizers.Tokenizer.from_file(str(tokenizer))
        self.tokenizer.no_padding()
        self.tokenizer.enable_truncation(max_length=max_tokens)
        self.index = index

    def inputs(self, names: Sequence[str], premise: str, claim: str) -> dict[str, NDArray[np.int64]]:
        encoded = self.tokenizer.encode(premise, claim)
        fields = {
            "input_ids": encoded.ids,
            "attention_mask": encoded.attention_mask,
            "token_type_ids": [0] * len(encoded.ids),
        }
        return {name: np.array([fields[name]], dtype=np.int64) for name in names}


def probabilities(onnx: Path, scorer: Scorer, pairs: Sequence[tuple[str, str]]) -> list[float]:
    import onnxruntime

    session = onnxruntime.InferenceSession(str(onnx), providers=["CPUExecutionProvider"])
    names = [i.name for i in session.get_inputs()]
    out = []
    for premise, claim in pairs:
        logits = np.asarray(session.run(None, scorer.inputs(names, premise, claim))[0], dtype=np.float64)[0]
        shifted = np.exp(logits - logits.max())
        out.append(float(shifted[scorer.index] / shifted.sum()))
    return out


def ranks(values: NDArray[np.float64]) -> NDArray[np.float64]:
    _, inverse, counts = np.unique(values, return_inverse=True, return_counts=True)
    ends = np.cumsum(counts)
    return np.asarray((ends - (counts - 1) / 2)[inverse], dtype=np.float64)


def parity(fp32: Sequence[float], int8: Sequence[float]) -> dict[str, Any]:
    a, b = ranks(np.asarray(fp32, dtype=np.float64)), ranks(np.asarray(int8, dtype=np.float64))
    spearman = float(np.corrcoef(a, b)[0, 1]) if a.std() and b.std() else float(np.array_equal(a, b))
    gap = quant.gap(fp32, int8)
    return {
        "pairs": len(fp32),
        "spearman": spearman,
        "max_gap": gap,
        "passed": spearman >= MIN_SPEARMAN and gap <= MAX_GAP,
    }


def export_stage(base_folder: Path, weights: Path | None, dest: Path) -> None:
    import torch

    from lumen_lab.adapter.model import load_base

    model = load_base(base_folder).model
    if weights is not None:
        model.load_state_dict(torch.load(weights, weights_only=True))
    onnx_export(model, dest)


def scores_stage(
    onnx: Path, tokenizer: Path, index: int, pairs: Sequence[tuple[str, str]]
) -> tuple[list[float], float]:
    started = time.perf_counter()
    values = probabilities(onnx, Scorer(tokenizer, index), pairs)
    return values, round(time.perf_counter() - started, 2)


def chosen(result: dict[str, Any]) -> str:
    return "int8" if result["passed"] else "fp32"


def backend_dir(
    base_folder: Path,
    weights: Path | None,
    dest: Path,
    name: str,
    probes: Sequence[tuple[str, str]],
    adapter: dict[str, Any],
    origin: tuple[str, str] = (REPO, REVISION),
    extra: dict[str, Any] | None = None,
) -> dict[str, Any]:
    if not probes:
        raise ValueError("parity needs probe pairs")
    config = json.loads((base_folder / "config.json").read_text(encoding="utf-8"))
    index = backends.supported_label(config)
    dest.mkdir(parents=True, exist_ok=True)
    fp32, int8 = dest / "model.fp32.onnx", dest / "model.onnx"
    peaks: dict[str, int] = {}
    _, peaks["export"] = quant.in_child(export_stage, base_folder, weights, fp32)
    _, peaks["quantise"] = quant.in_child(quantise, fp32, int8)
    tokenizer_path = base_folder / "tokenizer.json"
    (reference, fp32_seconds), peaks["scores_fp32"] = quant.in_child(scores_stage, fp32, tokenizer_path, index, probes)
    (scored, int8_seconds), peaks["scores_int8"] = quant.in_child(scores_stage, int8, tokenizer_path, index, probes)
    result = {**parity(reference, scored), "seconds_fp32": fp32_seconds, "seconds_int8": int8_seconds}
    result["shipped"] = chosen(result)
    if result["shipped"] == "fp32":
        fp32.replace(int8)
    for leftover in dest.glob("model.fp32.onnx*"):
        leftover.unlink()
    tokenizer = json.loads((base_folder / "tokenizer.json").read_text(encoding="utf-8"))
    pad_id = int(config.get("pad_token_id") or 0)
    pad_token = next((t["content"] for t in tokenizer.get("added_tokens", []) if t["id"] == pad_id), "[PAD]")
    (dest / "tokenizer.json").write_text(json.dumps(backends.padded(tokenizer, pad_id, pad_token)), encoding="utf-8")
    (dest / "config.json").write_text(json.dumps(config, indent=2), encoding="utf-8")
    record = {
        "name": name,
        "input": "pair",
        "template": None,
        "output": "sequence",
        "supported_index": index,
        "max_tokens": MAX_TOKENS,
        "thresholds": THRESHOLDS,
        "margin": MARGIN,
        "licence": "Apache-2.0",
        "source": f"https://huggingface.co/{origin[0]}",
        "revision": origin[1],
        "onnx_sha256": backends.sha256(int8),
        "export": {"tool": "lumen-lab learn train", "quantized": QUANTISED if result["shipped"] == "int8" else "none"},
        "adapter": {**adapter, "parity": result, "peak_rss_stages": peaks},
    }
    if extra is not None:
        shipped_peak = peaks["scores_int8" if result["shipped"] == "int8" else "scores_fp32"]
        record.update({**extra, "resident_mb": -(-shipped_peak // (1 << 20))})
    (dest / "backend.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    return record
